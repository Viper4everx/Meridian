//! The media player's Equalizer (D105, step 4), like your picture: ten
//! bands from 32 Hz to 16 kHz, presets, a preamp, Loudness and Stereo
//! Wide.
//!
//! The sound itself is changed by mpv, with the audio filters it already
//! has (from FFmpeg): one "equalizer" per band, "volume" for the preamp,
//! "dynaudnorm" for Loudness (it keeps quiet and loud parts at an even
//! level), "extrastereo" for Stereo Wide, and a limiter at the end so
//! boosts never crackle. The same settings work for films (step 5).

/// The ten bands, in Hz.
pub const BANDS: [u32; 10] = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

/// How far a band or the preamp goes up or down, in dB.
pub const RANGE: f32 = 12.0;

/// The presets: (name, gains in dB).
pub const PRESETS: [(&str, [f32; 10]); 8] = [
    ("Flat", [0.0; 10]),
    ("Warm", [3.0, 2.0, 1.0, 0.0, 0.0, -1.0, -1.0, -2.0, -2.0, -3.0]),
    ("Bass Boost", [6.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Vocal Clarity", [-2.0, -2.0, -1.0, 0.0, 2.0, 3.0, 3.0, 2.0, 0.0, -1.0]),
    ("Podcast", [-4.0, -3.0, -1.0, 1.0, 2.0, 3.0, 2.0, 0.0, -2.0, -4.0]),
    ("Electronic", [5.0, 4.0, 1.0, 0.0, -2.0, 1.0, 0.0, 1.0, 4.0, 5.0]),
    ("Rock", [4.0, 3.0, 1.0, -1.0, -2.0, -1.0, 1.0, 3.0, 4.0, 4.0]),
    ("Late Night", [-2.0, -1.0, 0.0, 1.0, 2.0, 2.0, 1.0, 0.0, -1.0, -3.0]),
];

/// The Equalizer's settings (kept with the Library's, in media.json).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Eq {
    #[serde(default)]
    pub on: bool,
    #[serde(default)]
    pub gains: [f32; 10],
    #[serde(default)]
    pub preamp: f32,
    #[serde(default)]
    pub loudness: bool,
    #[serde(default)]
    pub wide: bool,
}

impl Default for Eq {
    fn default() -> Eq {
        Eq {
            on: false,
            gains: [0.0; 10],
            preamp: 0.0,
            loudness: false,
            wide: false,
        }
    }
}

impl Eq {
    /// The preset the sliders match (None: the person's own, "Custom").
    pub fn preset(&self) -> Option<&'static str> {
        PRESETS
            .iter()
            .find(|(_, g)| g.iter().zip(self.gains).all(|(a, b)| (a - b).abs() < 0.05))
            .map(|(name, _)| *name)
    }

    pub fn use_preset(&mut self, name: &str) {
        if let Some((_, g)) = PRESETS.iter().find(|(n, _)| *n == name) {
            self.gains = *g;
        }
    }

    /// Back to flat, no preamp.
    pub fn reset(&mut self) {
        self.gains = [0.0; 10];
        self.preamp = 0.0;
    }

    /// mpv's audio filters for these settings ("": none, as when off).
    pub fn filters(&self) -> String {
        if !self.on {
            return String::new();
        }
        let mut parts: Vec<String> = Vec::new();
        if self.preamp.abs() >= 0.05 {
            parts.push(format!("volume={:.1}dB", self.preamp.clamp(-RANGE, RANGE)));
        }
        for (band, gain) in BANDS.iter().zip(self.gains) {
            if gain.abs() >= 0.05 {
                parts.push(format!(
                    "equalizer=f={band}:t=o:w=1:g={:.1}",
                    gain.clamp(-RANGE, RANGE)
                ));
            }
        }
        if self.loudness {
            parts.push("dynaudnorm=f=250:g=15".into());
        }
        if self.wide {
            parts.push("extrastereo=m=1.6".into());
        }
        if parts.is_empty() {
            return String::new();
        }
        // Never louder than the speakers take (no crackle from boosts).
        parts.push("alimiter=limit=0.95".into());
        format!("lavfi=[{}]", parts.join(","))
    }
}

/// "32", "1k", "16k" for a band.
pub fn band_label(hz: u32) -> String {
    if hz >= 1000 {
        format!("{}k", hz / 1000)
    } else {
        hz.to_string()
    }
}

/// "+3", "0", "−2" for a gain.
pub fn gain_label(db: f32) -> String {
    let n = db.round() as i32;
    match n {
        0 => "0".into(),
        n if n > 0 => format!("+{n}"),
        n => format!("−{}", -n),
    }
}

/// Sends the settings to the running player (none running: they are used
/// when it next starts). Blocking; quick.
pub fn apply(eq: &Eq) {
    crate::player::command(serde_json::json!(["set_property", "af", eq.filters()]));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_or_flat_changes_nothing() {
        let mut eq = Eq::default();
        assert_eq!(eq.filters(), "");
        eq.on = true;
        assert_eq!(eq.filters(), "");
    }

    #[test]
    fn settings_become_mpv_filters() {
        let mut eq = Eq {
            on: true,
            ..Eq::default()
        };
        eq.use_preset("Warm");
        assert_eq!(eq.preset(), Some("Warm"));
        eq.preamp = -2.0;
        eq.wide = true;
        let f = eq.filters();
        assert!(f.starts_with("lavfi=[volume=-2.0dB,equalizer=f=32:t=o:w=1:g=3.0,"), "{f}");
        assert!(f.contains("equalizer=f=16000:t=o:w=1:g=-3.0"));
        assert!(!f.contains("f=250:"), "0 dB bands are left out: {f}");
        assert!(f.ends_with("extrastereo=m=1.6,alimiter=limit=0.95]"));
        // Moving a slider: the person's own setting.
        eq.gains[4] = 2.0;
        assert_eq!(eq.preset(), None);
        eq.reset();
        assert_eq!(eq.preset(), Some("Flat"));
    }

    #[test]
    fn labels_read_like_the_picture() {
        assert_eq!(band_label(125), "125");
        assert_eq!(band_label(16000), "16k");
        assert_eq!(gain_label(3.0), "+3");
        assert_eq!(gain_label(-2.0), "−2");
        assert_eq!(gain_label(0.2), "0");
    }
}
