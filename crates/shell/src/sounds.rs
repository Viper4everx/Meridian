//! Sounds Meridian plays itself (Milestone 12, D40): the sound the expanded
//! Messages window plays when a channel member posts. Chosen in Settings →
//! Sound (Milestone 14): Chime (the first one), Bell, Pop, Rising, or Off.
//! The sounds are made here from a few notes, so no sound file or package
//! is needed. They play through PipeWire's `pw-play`.

use std::path::PathBuf;
use meridian_config::words::word;

const RATE: u32 = 44_100;

/// The sounds to choose from: setting value and name shown.
pub const SOUNDS: [(&str, &str); 4] = [
    ("chime", word("Chime")),
    ("bell", word("Bell")),
    ("pop", word("Pop")),
    ("rising", word("Rising")),
];

/// One sound's recipe: notes (frequency, start in seconds), how long it
/// lasts, how fast each note fades, and how much of the octave above is
/// mixed in (a bell-like shimmer).
struct Recipe {
    notes: &'static [(f32, f32)],
    length: f32,
    fade: f32,
    overtone: f32,
}

fn recipe(name: &str) -> Option<Recipe> {
    Some(match name {
        // Two notes, E6 then B5 (the Milestone 12 chime).
        "chime" => Recipe {
            notes: &[(1318.5, 0.0), (987.8, 0.11)],
            length: 0.55,
            fade: 9.0,
            overtone: 0.0,
        },
        // One ringing C6.
        "bell" => Recipe {
            notes: &[(1046.5, 0.0)],
            length: 0.9,
            fade: 5.0,
            overtone: 0.35,
        },
        // A short, low blip.
        "pop" => Recipe {
            notes: &[(440.0, 0.0)],
            length: 0.18,
            fade: 28.0,
            overtone: 0.0,
        },
        // G5, C6, E6 going up.
        "rising" => Recipe {
            notes: &[(784.0, 0.0), (1046.5, 0.08), (1318.5, 0.16)],
            length: 0.6,
            fade: 10.0,
            overtone: 0.0,
        },
        _ => return None,
    })
}

/// A sound as a WAV file (16-bit mono), quiet. None for "off" or an
/// unknown name.
pub fn sound_wav(name: &str) -> Option<Vec<u8>> {
    let r = recipe(name)?;
    let n = (RATE as f32 * r.length) as usize;
    let mut samples = vec![0.0_f32; n];
    for &(freq, start) in r.notes {
        let first = (start * RATE as f32) as usize;
        for (i, s) in samples.iter_mut().enumerate().skip(first) {
            let t = (i - first) as f32 / RATE as f32;
            // A quick rise, then a gentle fade.
            let envelope = (t / 0.008).min(1.0) * (-t * r.fade).exp();
            let wave = (std::f32::consts::TAU * freq * t).sin()
                + r.overtone * (std::f32::consts::TAU * 2.0 * freq * t).sin();
            *s += wave * envelope;
        }
    }
    let volume = 0.22 * f32::from(i16::MAX) / (1.0 + r.overtone);
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|s| ((s * volume).clamp(-32_000.0, 32_000.0) as i16).to_le_bytes())
        .collect();
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // plain samples
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
    wav.extend_from_slice(&data);
    Some(wav)
}

/// Plays a sound (written once to the person's private runtime folder).
/// Does nothing for "off", or if the sound can't be played.
pub fn play(name: &str) {
    let Some(wav) = sound_wav(name) else {
        return;
    };
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
        return;
    };
    let file = dir.join(format!("meridian-sound-{name}.wav"));
    if !file.exists() && std::fs::write(&file, wav).is_err() {
        return;
    }
    if let Err(e) = std::process::Command::new("pw-play")
        .arg(&file)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        tracing::warn!("sound: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_a_short_quiet_wav() {
        for (name, _) in SOUNDS {
            let w = sound_wav(name).unwrap_or_default();
            assert_eq!(&w[0..4], b"RIFF", "{name}");
            assert_eq!(&w[8..16], b"WAVEfmt ");
            let data_len = u32::from_le_bytes([w[40], w[41], w[42], w[43]]) as usize;
            assert_eq!(w.len(), 44 + data_len);
            let seconds = data_len as f32 / (RATE as f32 * 2.0);
            assert!((0.1..1.0).contains(&seconds), "{name}: {seconds}");
            // Quiet: never near full volume.
            let loudest = w[44..]
                .chunks(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
                .max()
                .unwrap_or(0);
            assert!(loudest > 1000 && loudest < 16_000, "{name}: {loudest}");
        }
        assert!(sound_wav("off").is_none());
    }
}
