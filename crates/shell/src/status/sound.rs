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
}
