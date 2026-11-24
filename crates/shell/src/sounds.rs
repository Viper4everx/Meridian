//! Sounds Meridian plays itself (Milestone 12, D40): today only the soft
//! chime the expanded Messages window plays when a channel member posts.
//! The chime is made here (two short, gentle notes), so no sound file or
//! package is needed; choosing another sound goes into Settings
//! (Milestone 14). It plays through PipeWire's `pw-play`.

use std::path::PathBuf;

const RATE: u32 = 44_100;

/// The chime as a WAV file (16-bit mono): two notes, E6 then B5, each
/// fading out, about half a second, quiet.
pub fn chime_wav() -> Vec<u8> {
    let notes = [(1318.5_f32, 0.0_f32), (987.8, 0.11)];
    let length = 0.55_f32;
    let n = (RATE as f32 * length) as usize;
    let mut samples = vec![0.0_f32; n];
    for (freq, start) in notes {
        let first = (start * RATE as f32) as usize;
        for (i, s) in samples.iter_mut().enumerate().skip(first) {
            let t = (i - first) as f32 / RATE as f32;
            // A quick rise, then a gentle fade.
            let envelope = (t / 0.008).min(1.0) * (-t * 9.0).exp();
            *s += (std::f32::consts::TAU * freq * t).sin() * envelope;
        }
    }
    let volume = 0.22 * f32::from(i16::MAX);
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
    wav
}

/// Plays the chime (written once to the person's private runtime folder).
/// Does nothing if the sound can't be played.
pub fn play_chime() {
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
        return;
    };
    let file = dir.join("meridian-chime.wav");
    if !file.exists() && std::fs::write(&file, chime_wav()).is_err() {
        return;
    }
    if let Err(e) = std::process::Command::new("pw-play")
        .arg(&file)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        tracing::warn!("chime: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chime_is_a_short_quiet_wav() {
        let w = chime_wav();
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        let data_len = u32::from_le_bytes([w[40], w[41], w[42], w[43]]) as usize;
        assert_eq!(w.len(), 44 + data_len);
        let seconds = data_len as f32 / (RATE as f32 * 2.0);
        assert!((0.4..0.7).contains(&seconds));
        // Quiet: never near full volume.
        let loudest = w[44..]
            .chunks(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
            .max()
            .unwrap_or(0);
        assert!(loudest > 1000 && loudest < 16_000, "{loudest}");
    }
}
