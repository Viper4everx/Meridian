//! Volume, from PipeWire's command-line tool `wpctl`, checked every 2 s.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundState {
    /// 0 (silent) to 3 (loud): the number of waves on the speaker.
    pub level: u8,
    pub muted: bool,
}

/// Reads `wpctl get-volume` output, like `Volume: 0.40` or
/// `Volume: 0.40 [MUTED]`.
pub fn parse(output: &str) -> Option<SoundState> {
    let rest = output.trim().strip_prefix("Volume:")?.trim();
    let mut words = rest.split_whitespace();
    let volume: f32 = words.next()?.parse().ok()?;
    let muted = words.any(|w| w == "[MUTED]");
    let level = if volume <= 0.0 {
        0
    } else if volume < 0.34 {
        1
    } else if volume < 0.67 {
        2
    } else {
        3
    };
    Some(SoundState { level, muted })
}

/// `None` when there is no sound output (no device, or the sound service is
/// not running): the bar then hides the symbol.
pub async fn read() -> Option<SoundState> {
    let output = tokio::process::Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse(&String::from_utf8_lossy(&output.stdout))
}

pub const EVERY: Duration = Duration::from_secs(2);

/// One output or input device (Milestone 9, Sound panel).
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// PipeWire's id, for wpctl.
    pub id: u32,
    pub name: String,
    /// The one sound goes to (or comes from) now.
    pub default: bool,
    /// 0.0 to 1.0 (can be above 1.0 if an app boosted it).
    pub volume: f32,
    pub muted: bool,
}

/// Outputs and inputs, from `wpctl status`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Devices {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
}

impl Devices {
    pub fn default_output(&self) -> Option<&Device> {
        self.outputs
            .iter()
            .find(|d| d.default)
            .or(self.outputs.first())
    }

    pub fn default_input(&self) -> Option<&Device> {
        self.inputs
            .iter()
            .find(|d| d.default)
            .or(self.inputs.first())
    }
}

/// Reads the Audio part of `wpctl status`: lines like
/// ` │  *   52. Built-in Audio Analog Stereo        [vol: 0.40]` under
/// "Sinks:" (outputs) and "Sources:" (inputs). "*" marks the default;
/// "MUTED" follows the volume when muted.
pub fn parse_status(text: &str) -> Devices {
    #[derive(PartialEq)]
    enum Part {
        Other,
        Sinks,
        Sources,
    }
    let mut out = Devices::default();
    let mut in_audio = false;
    let mut part = Part::Other;
    for line in text.lines() {
        if !line.starts_with(' ') && !line.trim().is_empty() {
            // A top-level heading: Audio, Video, Settings…
            in_audio = line.trim() == "Audio";
            part = Part::Other;
            continue;
        }
        if !in_audio {
            continue;
        }
        let clean: String = line
            .chars()
            .map(|c| {
                if matches!(c, '│' | '├' | '└' | '─') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let t = clean.trim();
        if t.ends_with(':') {
            part = match t {
                "Sinks:" => Part::Sinks,
                "Sources:" => Part::Sources,
                _ => Part::Other,
            };
            continue;
        }
        if part == Part::Other || t.is_empty() {
            continue;
        }
        let (default, rest) = match t.strip_prefix('*') {
            Some(r) => (true, r.trim_start()),
            None => (false, t),
        };
        let Some((id, rest)) = rest.split_once('.') else {
            continue;
        };
        let Ok(id) = id.trim().parse::<u32>() else {
            continue;
        };
        let (name, vol) = match rest.rfind("[vol:") {
            Some(i) => (rest[..i].trim(), &rest[i + 5..]),
            None => (rest.trim(), ""),
        };
        let vol = vol.trim_end_matches(']');
        let mut words = vol.split_whitespace();
        let volume = words.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let muted = words.any(|w| w == "MUTED");
        let device = Device {
            id,
            name: name.to_string(),
            default,
            volume,
            muted,
        };
        match part {
            Part::Sinks => out.outputs.push(device),
            Part::Sources => out.inputs.push(device),
            Part::Other => {}
        }
    }
    out
}

pub async fn devices() -> Devices {
    let output = tokio::process::Command::new("wpctl")
        .arg("status")
        .output()
        .await;
    match output {
        Ok(o) if o.status.success() => parse_status(&String::from_utf8_lossy(&o.stdout)),
        _ => Devices::default(),
    }
}

/// Runs `wpctl ARGS` (set-volume, set-mute, set-default).
pub async fn wpctl(args: Vec<String>) {
    if let Err(err) = tokio::process::Command::new("wpctl")
        .args(&args)
        .status()
        .await
    {
        tracing::warn!("wpctl: {err}");
    }
}

/// "40%".
pub fn percent(volume: f32) -> String {
    format!("{}%", (volume * 100.0).round().clamp(0.0, 150.0) as u32)
}

/// The loudest sample in a block of 16-bit little-endian sound, 0.0 to 1.0.
pub fn peak(bytes: &[u8]) -> f32 {
    bytes
        .chunks_exact(2)
        .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])).abs() / 32768.0)
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_wpctl_output() {
        assert_eq!(
            parse("Volume: 0.40\n"),
            Some(SoundState {
                level: 2,
                muted: false
            })
        );
        assert_eq!(
            parse("Volume: 0.80 [MUTED]"),
            Some(SoundState {
                level: 3,
                muted: true
            })
        );
        assert_eq!(
            parse("Volume: 0.00"),
            Some(SoundState {
                level: 0,
                muted: false
            })
        );
        assert_eq!(
            parse("Volume: 0.10"),
            Some(SoundState {
                level: 1,
                muted: false
            })
        );
        assert_eq!(
            parse("Volume: 1.30"),
            Some(SoundState {
                level: 3,
                muted: false
            })
        );
        assert_eq!(parse("Translate ID error"), None);
        assert_eq!(parse(""), None);
    }

    const STATUS: &str = "PipeWire 'pipewire-0' [1.4.2, amina@distro-name, cookie:1745083450]
 └─ Clients:
        33. WirePlumber                         [1.4.2, amina@distro-name, pid:1247]

Audio
 ├─ Devices:
 │      48. Built-in Audio                      [alsa]
 │
 ├─ Sinks:
 │  *   52. Built-in Audio Analog Stereo        [vol: 0.40]
 │      60. USB Headset                         [vol: 0.75 MUTED]
 │
 ├─ Sources:
 │  *   53. Built-in Audio Analog Stereo        [vol: 1.00]
 │
 ├─ Filters:
 │
 └─ Streams:
        70. Brave                               [vol: 0.50]

Video
 ├─ Sinks:
 │      90. Not audio                           [vol: 1.00]
";

    #[test]
    fn reads_the_device_lists() {
        let d = parse_status(STATUS);
        assert_eq!(d.outputs.len(), 2);
        assert_eq!(
            d.outputs[0],
            Device {
                id: 52,
                name: "Built-in Audio Analog Stereo".into(),
                default: true,
                volume: 0.40,
                muted: false
            }
        );
        assert_eq!(d.outputs[1].name, "USB Headset");
        assert!(d.outputs[1].muted && !d.outputs[1].default);
        assert_eq!(d.inputs.len(), 1);
        assert_eq!(d.inputs[0].id, 53);
        assert_eq!(d.default_output().map(|o| o.id), Some(52));
        // Streams and other sections are not devices.
        assert!(d.outputs.iter().all(|o| o.id != 70 && o.id != 90));
        assert_eq!(parse_status(""), Devices::default());
    }

    #[test]
    fn levels_and_text() {
        assert_eq!(percent(0.404), "40%");
        assert_eq!(percent(1.0), "100%");
        assert_eq!(peak(&[0, 0, 0, 0x40]), 0.5);
        assert_eq!(peak(&[0xff, 0x7f]), 32767.0 / 32768.0);
        assert_eq!(peak(&[]), 0.0);
    }
}
