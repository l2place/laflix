use serde::{Deserialize, Serialize};

/// User-facing application settings, stored as a single JSON document in SQLite.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub skip_seconds: u32,
    pub skip_long_seconds: u32,
    pub volume: f32,
    pub autoplay_next: bool,
    pub allow_local_addons: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            skip_seconds: 10,
            skip_long_seconds: 30,
            volume: 0.8,
            autoplay_next: true,
            allow_local_addons: false,
        }
    }
}

impl Settings {
    /// Clamp values to the ranges the UI exposes so a hand-edited DB cannot
    /// produce out-of-range playback commands.
    pub fn normalize(&mut self) {
        self.skip_seconds = self.skip_seconds.clamp(1, 60);
        self.skip_long_seconds = self.skip_long_seconds.clamp(1, 60);
        if !self.volume.is_finite() {
            self.volume = 0.8;
        }
        self.volume = self.volume.clamp(0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_intervals_are_clamped_to_one_through_sixty() {
        let mut settings = Settings {
            skip_seconds: 0,
            skip_long_seconds: 600,
            ..Default::default()
        };
        settings.normalize();
        assert_eq!(settings.skip_seconds, 1);
        assert_eq!(settings.skip_long_seconds, 60);

        settings.skip_seconds = 120;
        settings.skip_long_seconds = 0;
        settings.normalize();
        assert_eq!(settings.skip_seconds, 60);
        assert_eq!(settings.skip_long_seconds, 1);
    }
}
