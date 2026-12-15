//! Runtime state: which profile is active, current sensitivity, ADS state.
//! Returns `Effect`s for the Windows layer to carry out, so it stays testable.

use crate::config::{Action, Config, Profile};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Up,
    Down,
    Neutral,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// Apply every setting of the active profile (speed, accel, clicks, scroll, swap).
    ApplyAll,
    /// Only change the pointer speed.
    SetSpeed(u8),
    /// Short audio cue.
    Feedback(Tone),
}

pub struct Engine {
    cfg: Config,
    /// Current pointer speed (starts at the profile value, side buttons nudge it).
    speed: u8,
    ads_on: bool,
    aiming: bool,
}

impl Engine {
    pub fn new(mut cfg: Config) -> Engine {
        cfg.sanitize();
        let p = &cfg.profiles[cfg.active];
        let (speed, ads_on) = (p.pointer_speed, p.ads_enabled);
        Engine {
            cfg,
            speed,
            ads_on,
            aiming: false,
        }
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }
    pub fn profile(&self) -> &Profile {
        &self.cfg.profiles[self.cfg.active]
    }
    pub fn active_index(&self) -> usize {
        self.cfg.active
    }
    pub fn speed(&self) -> u8 {
        self.speed
    }
    pub fn ads_on(&self) -> bool {
        self.ads_on
    }
    pub fn aiming(&self) -> bool {
        self.aiming
    }

    pub fn tip(&self) -> String {
        format!(
            "MouseHelper | {} | speed {} | ADS {}",
            self.profile().name,
            self.speed,
            if self.ads_on { "on" } else { "off" }
        )
    }

    fn reset_runtime(&mut self) {
        let p = &self.cfg.profiles[self.cfg.active];
        self.speed = p.pointer_speed;
        self.ads_on = p.ads_enabled;
        self.aiming = false;
    }

    /// Switch to a profile by index.
    pub fn select(&mut self, idx: usize) -> Vec<Effect> {
        if idx >= self.cfg.profiles.len() {
            return vec![];
        }
        self.cfg.active = idx;
        self.reset_runtime();
        vec![Effect::ApplyAll]
    }

    /// New config arrived from the settings window.
    pub fn reload(&mut self, mut cfg: Config) -> Vec<Effect> {
        cfg.sanitize();
        self.cfg = cfg;
        self.reset_runtime();
        vec![Effect::ApplyAll, Effect::Feedback(Tone::Neutral)]
    }

    fn step_profile(&mut self, forward: bool) -> Vec<Effect> {
        let n = self.cfg.profiles.len();
        if n < 2 {
            return vec![Effect::Feedback(Tone::Neutral)];
        }
        let next = if forward {
            (self.cfg.active + 1) % n
        } else {
            (self.cfg.active + n - 1) % n
        };
        let mut fx = self.select(next);
        fx.push(Effect::Feedback(if forward {
            Tone::Up
        } else {
            Tone::Down
        }));
        fx
    }

    fn nudge(&mut self, delta: i8) -> Vec<Effect> {
        let new = (self.speed as i16 + delta as i16).clamp(1, 20) as u8;
        let tone = if delta > 0 { Tone::Up } else { Tone::Down };
        if new == self.speed {
            return vec![Effect::Feedback(Tone::Neutral)];
        }
        self.speed = new;
        let mut fx = Vec::new();
        if !self.aiming {
            fx.push(Effect::SetSpeed(new));
        }
        fx.push(Effect::Feedback(tone));
        fx
    }

    pub fn do_action(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::None => vec![],
            Action::NextProfile => self.step_profile(true),
            Action::PrevProfile => self.step_profile(false),
            Action::SensitivityUp => self.nudge(1),
            Action::SensitivityDown => self.nudge(-1),
            Action::ResetSensitivity => {
                self.speed = self.profile().pointer_speed;
                let mut fx = Vec::new();
                if !self.aiming {
                    fx.push(Effect::SetSpeed(self.speed));
                }
                fx.push(Effect::Feedback(Tone::Neutral));
                fx
            }
            Action::ToggleAds => {
                self.ads_on = !self.ads_on;
                let mut fx = Vec::new();
                if !self.ads_on && self.aiming {
                    self.aiming = false;
                    fx.push(Effect::SetSpeed(self.speed));
                }
                fx.push(Effect::Feedback(if self.ads_on {
                    Tone::Up
                } else {
                    Tone::Down
                }));
                fx
            }
        }
    }

    /// Right mouse button pressed.
    pub fn ads_down(&mut self) -> Vec<Effect> {
        if self.ads_on && !self.aiming {
            self.aiming = true;
            vec![Effect::SetSpeed(self.profile().ads_speed)]
        } else {
            vec![]
        }
    }

    /// Right mouse button released.
    pub fn ads_up(&mut self) -> Vec<Effect> {
        if self.aiming {
            self.aiming = false;
            vec![Effect::SetSpeed(self.speed)]
        } else {
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> Engine {
        Engine::new(Config::default())
    }

    #[test]
    fn starts_on_first_profile() {
        let e = engine();
        assert_eq!(e.active_index(), 0);
        assert_eq!(e.speed(), 10);
        assert!(!e.ads_on()); // Desktop profile has ADS off
    }

    #[test]
    fn next_and_prev_wrap_around() {
        let mut e = engine();
        let n = e.config().profiles.len();
        e.do_action(Action::PrevProfile);
        assert_eq!(e.active_index(), n - 1);
        e.do_action(Action::NextProfile);
        assert_eq!(e.active_index(), 0);
    }

    #[test]
    fn profile_switch_applies_everything_and_loads_ads() {
        let mut e = engine();
        let fx = e.do_action(Action::NextProfile);
        assert!(fx.contains(&Effect::ApplyAll));
        assert!(e.ads_on()); // game profile has ADS on
    }

    #[test]
    fn sensitivity_nudges_and_clamps() {
        let mut e = engine();
        e.do_action(Action::SensitivityUp);
        assert_eq!(e.speed(), 11);
        for _ in 0..50 {
            e.do_action(Action::SensitivityUp);
        }
        assert_eq!(e.speed(), 20);
        for _ in 0..50 {
            e.do_action(Action::SensitivityDown);
        }
        assert_eq!(e.speed(), 1);
        e.do_action(Action::ResetSensitivity);
        assert_eq!(e.speed(), 10);
    }

    #[test]
    fn ads_slows_down_then_restores() {
        let mut e = engine();
        e.do_action(Action::NextProfile); // GTA 5, ads_speed 4
        assert_eq!(e.ads_down(), vec![Effect::SetSpeed(4)]);
        assert!(e.aiming());
        // pressing again while aiming does nothing
        assert!(e.ads_down().is_empty());
        e.do_action(Action::SensitivityUp); // while aiming: should not change pointer speed yet
        assert_eq!(e.ads_up(), vec![Effect::SetSpeed(11)]);
        assert!(e.ads_up().is_empty());
    }

    #[test]
    fn ads_does_nothing_when_disabled() {
        let mut e = engine(); // Desktop: ADS off
        assert!(e.ads_down().is_empty());
        assert!(!e.aiming());
    }

    #[test]
    fn disabling_ads_while_aiming_restores_speed() {
        let mut e = engine();
        e.do_action(Action::NextProfile);
        e.ads_down();
        let fx = e.do_action(Action::ToggleAds);
        assert!(fx.contains(&Effect::SetSpeed(10)));
        assert!(!e.aiming());
    }

    #[test]
    fn reload_resets_runtime_state() {
        let mut e = engine();
        e.do_action(Action::SensitivityUp);
        let fx = e.reload(Config::default());
        assert!(fx.contains(&Effect::ApplyAll));
        assert_eq!(e.speed(), 10);
    }

    #[test]
    fn select_out_of_range_is_ignored() {
        let mut e = engine();
        assert!(e.select(99).is_empty());
        assert_eq!(e.active_index(), 0);
    }
}
