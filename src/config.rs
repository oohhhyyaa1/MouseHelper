//! Profiles and settings, stored as JSON in %APPDATA%\MouseHelper\config.json

use crate::device::MouseSettings;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// What a side button press can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    None,
    NextProfile,
    PrevProfile,
    ToggleAds,
    SensitivityUp,
    SensitivityDown,
    ResetSensitivity,
}

impl Action {
    pub const ALL: [Action; 7] = [
        Action::None,
        Action::NextProfile,
        Action::PrevProfile,
        Action::ToggleAds,
        Action::SensitivityUp,
        Action::SensitivityDown,
        Action::ResetSensitivity,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Action::None => "Do nothing (pass through)",
            Action::NextProfile => "Next profile",
            Action::PrevProfile => "Previous profile",
            Action::ToggleAds => "Toggle ADS slowdown",
            Action::SensitivityUp => "Sensitivity up",
            Action::SensitivityDown => "Sensitivity down",
            Action::ResetSensitivity => "Reset sensitivity",
        }
    }
}

/// Actions for one side button: a single press and a quick double press.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ButtonMap {
    pub press: Action,
    pub double_press: Action,
}

impl ButtonMap {
    pub const NONE: ButtonMap = ButtonMap {
        press: Action::None,
        double_press: Action::None,
    };

    /// A button is "mapped" when it does something, so the app should swallow it.
    pub fn is_mapped(&self) -> bool {
        self.press != Action::None || self.double_press != Action::None
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// Windows pointer speed, 1 (slowest) to 20 (fastest). 10 is the Windows default.
    pub pointer_speed: u8,
    /// "Enhance pointer precision" (mouse acceleration). Off is better for aiming.
    pub enhance_precision: bool,
    /// Lower the pointer speed while the right mouse button is held.
    pub ads_enabled: bool,
    pub ads_speed: u8,
    /// Windows double-click time in milliseconds.
    pub double_click_ms: u32,
    pub swap_buttons: bool,
    pub scroll_lines: u32,
    pub side_back: ButtonMap,
    pub side_forward: ButtonMap,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: "New profile".to_string(),
            pointer_speed: 10,
            enhance_precision: false,
            ads_enabled: true,
            ads_speed: 4,
            double_click_ms: 500,
            swap_buttons: false,
            scroll_lines: 3,
            side_back: ButtonMap {
                press: Action::SensitivityDown,
                double_press: Action::PrevProfile,
            },
            side_forward: ButtonMap {
                press: Action::SensitivityUp,
                double_press: Action::NextProfile,
            },
        }
    }
}

impl Profile {
    pub fn game(name: &str) -> Profile {
        Profile {
            name: name.to_string(),
            ..Profile::default()
        }
    }

    pub fn desktop() -> Profile {
        Profile {
            name: "Desktop".to_string(),
            pointer_speed: 10,
            enhance_precision: true,
            ads_enabled: false,
            side_back: ButtonMap::NONE,
            side_forward: ButtonMap::NONE,
            ..Profile::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Index of the active profile.
    pub active: usize,
    /// Max gap between two presses to count as a double press (ms).
    pub double_press_ms: u32,
    /// Short beep when sensitivity or profile changes (useful in fullscreen games).
    pub sound_feedback: bool,
    /// Which mouse the profiles are for, and the click chatter fix.
    pub mouse: MouseSettings,
    pub profiles: Vec<Profile>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            active: 0,
            double_press_ms: 250,
            sound_feedback: true,
            mouse: MouseSettings::default(),
            profiles: vec![
                Profile::desktop(),
                Profile::game("GTA 5"),
                Profile::game("Watch Dogs 2"),
                Profile::game("Red Dead Redemption 2"),
            ],
        }
    }
}

pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("MouseHelper")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

impl Config {
    /// Clamp everything into safe ranges so a hand-edited file can't break the app.
    pub fn sanitize(&mut self) {
        if self.profiles.is_empty() {
            self.profiles.push(Profile::desktop());
        }
        if self.active >= self.profiles.len() {
            self.active = 0;
        }
        self.double_press_ms = self.double_press_ms.clamp(120, 600);
        self.mouse.sanitize();
        for p in &mut self.profiles {
            p.pointer_speed = p.pointer_speed.clamp(1, 20);
            p.ads_speed = p.ads_speed.clamp(1, 20);
            p.double_click_ms = p.double_click_ms.clamp(200, 900);
            p.scroll_lines = p.scroll_lines.clamp(1, 20);
            if p.name.trim().is_empty() {
                p.name = "Profile".to_string();
            }
            if p.name.chars().count() > 40 {
                p.name = p.name.chars().take(40).collect();
            }
        }
    }

    /// Load the config, creating a default one on first run.
    pub fn load() -> Config {
        let path = config_path();
        let mut cfg = match std::fs::read_to_string(&path) {
            // Notepad and PowerShell may add a UTF-8 BOM, which serde_json rejects.
            Ok(text) => match serde_json::from_str::<Config>(text.trim_start_matches('\u{feff}')) {
                Ok(c) => c,
                Err(_) => {
                    // Keep the broken file so a later save can't wipe the user's profiles.
                    let _ = std::fs::copy(&path, config_dir().join("config.broken.json"));
                    Config::default()
                }
            },
            Err(_) => {
                let c = Config::default();
                let _ = c.save();
                c
            }
        };
        cfg.sanitize();
        cfg
    }

    pub fn save(&self) -> std::io::Result<()> {
        let dir = config_dir();
        std::fs::create_dir_all(&dir)?;
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        // Write to a temp file first so a crash can't leave a half-written config.
        let tmp = dir.join("config.json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, config_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_roundtrips_through_json() {
        let cfg = Config::default();
        let text = serde_json::to_string(&cfg).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(cfg, back);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let cfg: Config = serde_json::from_str(r#"{"profiles":[{"name":"X"}]}"#).unwrap();
        assert_eq!(cfg.profiles.len(), 1);
        assert_eq!(cfg.profiles[0].pointer_speed, 10);
    }

    #[test]
    fn sanitize_clamps_and_repairs() {
        let mut cfg = Config {
            active: 99,
            double_press_ms: 5,
            sound_feedback: true,
            mouse: MouseSettings::default(),
            profiles: vec![Profile {
                pointer_speed: 200,
                ads_speed: 0,
                double_click_ms: 1,
                scroll_lines: 500,
                name: "   ".into(),
                ..Profile::default()
            }],
        };
        cfg.sanitize();
        assert_eq!(cfg.active, 0);
        assert_eq!(cfg.double_press_ms, 120);
        let p = &cfg.profiles[0];
        assert_eq!((p.pointer_speed, p.ads_speed), (20, 1));
        assert_eq!((p.double_click_ms, p.scroll_lines), (200, 20));
        assert_eq!(p.name, "Profile");

        let mut empty = Config {
            profiles: vec![],
            ..Config::default()
        };
        empty.sanitize();
        assert_eq!(empty.profiles.len(), 1);
    }
}
