//! Single press vs double press detection for the side buttons.
//!
//! Pure logic with no Windows calls, so it can be unit tested anywhere.
//! The tray app owns the timers: when `on_press` returns `StartTimer` it starts a
//! timer of `double_press_ms`, and calls `on_timeout` when that timer fires.

use crate::config::{Action, ButtonMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Btn {
    Back = 0,
    Forward = 1,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Run this action now (and cancel any timer for the button).
    Fire(Action),
    /// First press of a possible double press: start the wait timer.
    StartTimer,
    /// Button is not mapped, nothing to do.
    Ignore,
}

#[derive(Default)]
pub struct PressTracker {
    pending: [bool; 2],
}

impl PressTracker {
    pub fn on_press(&mut self, btn: Btn, map: &ButtonMap) -> Step {
        let i = btn as usize;
        if !map.is_mapped() {
            self.pending[i] = false;
            return Step::Ignore;
        }
        // No double press action: react instantly, no waiting.
        if map.double_press == Action::None {
            self.pending[i] = false;
            return Step::Fire(map.press);
        }
        if self.pending[i] {
            self.pending[i] = false;
            Step::Fire(map.double_press)
        } else {
            self.pending[i] = true;
            Step::StartTimer
        }
    }

    /// The wait timer expired with no second press: it was a single press.
    pub fn on_timeout(&mut self, btn: Btn, map: &ButtonMap) -> Option<Action> {
        let i = btn as usize;
        if self.pending[i] {
            self.pending[i] = false;
            Some(map.press)
        } else {
            None
        }
    }

    pub fn cancel_all(&mut self) {
        self.pending = [false; 2];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn both() -> ButtonMap {
        ButtonMap {
            press: Action::SensitivityUp,
            double_press: Action::NextProfile,
        }
    }

    #[test]
    fn unmapped_button_is_ignored() {
        let mut t = PressTracker::default();
        assert_eq!(t.on_press(Btn::Back, &ButtonMap::NONE), Step::Ignore);
    }

    #[test]
    fn single_action_fires_instantly() {
        let mut t = PressTracker::default();
        let map = ButtonMap {
            press: Action::ToggleAds,
            double_press: Action::None,
        };
        assert_eq!(t.on_press(Btn::Back, &map), Step::Fire(Action::ToggleAds));
        // no pending state left behind
        assert_eq!(t.on_timeout(Btn::Back, &map), None);
    }

    #[test]
    fn single_press_fires_after_timeout() {
        let mut t = PressTracker::default();
        assert_eq!(t.on_press(Btn::Forward, &both()), Step::StartTimer);
        assert_eq!(
            t.on_timeout(Btn::Forward, &both()),
            Some(Action::SensitivityUp)
        );
        // a second timeout does nothing
        assert_eq!(t.on_timeout(Btn::Forward, &both()), None);
    }

    #[test]
    fn double_press_fires_double_action_only() {
        let mut t = PressTracker::default();
        assert_eq!(t.on_press(Btn::Forward, &both()), Step::StartTimer);
        assert_eq!(
            t.on_press(Btn::Forward, &both()),
            Step::Fire(Action::NextProfile)
        );
        // timer should now find nothing pending
        assert_eq!(t.on_timeout(Btn::Forward, &both()), None);
    }

    #[test]
    fn buttons_are_tracked_independently() {
        let mut t = PressTracker::default();
        assert_eq!(t.on_press(Btn::Back, &both()), Step::StartTimer);
        assert_eq!(t.on_press(Btn::Forward, &both()), Step::StartTimer);
        assert_eq!(
            t.on_timeout(Btn::Back, &both()),
            Some(Action::SensitivityUp)
        );
        assert_eq!(
            t.on_timeout(Btn::Forward, &both()),
            Some(Action::SensitivityUp)
        );
    }

    #[test]
    fn cancel_all_clears_pending() {
        let mut t = PressTracker::default();
        t.on_press(Btn::Back, &both());
        t.cancel_all();
        assert_eq!(t.on_timeout(Btn::Back, &both()), None);
    }
}
