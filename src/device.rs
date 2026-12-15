//! Which mouse the profiles are for.
//!
//! MouseHelper is tuned for cheap wireless 5-button mice (a 2.4 GHz USB dongle or
//! Bluetooth) used on a laptop. By default any external mouse counts and the
//! built-in touchpad does not. You can also pin one exact mouse by its USB ids.
//!
//! Pure logic, no Windows calls, so it is tested on any OS.

use serde::{Deserialize, Serialize};

/// USB vendor and product id of a mouse (or of its dongle).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MouseId {
    pub vid: u16,
    pub pid: u16,
}

impl std::fmt::Display for MouseId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04X}:{:04X}", self.vid, self.pid)
    }
}

/// Read the vendor and product id out of a Windows device path.
///
/// USB:       `\\?\HID#VID_3151&PID_3020&MI_01&Col01#8&2540b7&0&0000#{...}`
/// Bluetooth: `\\?\HID#{00001124-...}_VID&0002046d_PID&b016&Col01#...`
/// Built-in touchpads (`\\?\HID#SYNA2BA6&Col01#...`) have no ids and return None.
pub fn parse_ids(path: &str) -> Option<MouseId> {
    let up = path.to_ascii_uppercase();
    let vid = hex_after(&up, &["VID_", "VID&"])?;
    let pid = hex_after(&up, &["PID_", "PID&"])?;
    Some(MouseId {
        vid: vid as u16,
        pid: pid as u16,
    })
}

fn hex_after(s: &str, keys: &[&str]) -> Option<u32> {
    for key in keys {
        if let Some(pos) = s.find(key) {
            let digits: String = s[pos + key.len()..]
                .chars()
                .take_while(|c| c.is_ascii_hexdigit())
                .collect();
            // Bluetooth uses 8 digits (a 4 digit source prefix + the 4 digit id).
            if digits.len() >= 4 {
                return u32::from_str_radix(&digits[digits.len() - 4..], 16).ok();
            }
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseSettings {
    /// None = any external (USB or Bluetooth) mouse. Some = only this exact mouse.
    pub pinned: Option<MouseId>,
    /// Display name of the pinned mouse, so settings can show it while unplugged.
    pub pinned_name: String,
    /// Profiles only apply while your mouse is connected and is the one moving.
    /// The touchpad and other mice keep your normal Windows settings.
    pub follow_mouse: bool,
    /// Click chatter fix in ms (0 = off). Cheap switches can turn one click into
    /// two; releases are held this long and a bounce inside that time is ignored.
    pub click_fix_ms: u32,
}

impl Default for MouseSettings {
    fn default() -> Self {
        MouseSettings {
            pinned: None,
            pinned_name: String::new(),
            follow_mouse: true,
            click_fix_ms: 0,
        }
    }
}

pub const CLICK_FIX_MAX_MS: u32 = 60;

impl MouseSettings {
    pub fn sanitize(&mut self) {
        self.click_fix_ms = self.click_fix_ms.min(CLICK_FIX_MAX_MS);
        if self.pinned.is_none() {
            self.pinned_name.clear();
        }
    }

    /// Is a device with these ids (None = built-in, no ids) "your mouse"?
    pub fn matches(&self, ids: Option<MouseId>) -> bool {
        match (self.pinned, ids) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(p), Some(id)) => p == id,
        }
    }
}

/// Decides whether the active profile should be applied right now.
///
/// `live` is true when the profile is in effect. When `follow_mouse` is off it is
/// always true (the old behaviour).
#[derive(Debug)]
pub struct Presence {
    connected: bool,
    using_mouse: bool,
}

impl Default for Presence {
    fn default() -> Self {
        Presence {
            connected: false,
            using_mouse: true,
        }
    }
}

impl Presence {
    pub fn live(&self, s: &MouseSettings) -> bool {
        !s.follow_mouse || (self.connected && self.using_mouse)
    }

    /// The set of connected devices changed. Returns the new `live` value.
    pub fn set_connected(&mut self, connected: bool, s: &MouseSettings) -> bool {
        if connected && !self.connected {
            // Just plugged in: assume it is about to be used.
            self.using_mouse = true;
        }
        self.connected = connected;
        self.live(s)
    }

    /// Movement or a click came from a device. Returns the new `live` value.
    pub fn input_from(&mut self, is_mouse: bool, s: &MouseSettings) -> bool {
        self.using_mouse = is_mouse;
        self.live(s)
    }

    pub fn connected(&self) -> bool {
        self.connected
    }
    pub fn using_mouse(&self) -> bool {
        self.using_mouse
    }
}

/// Click chatter filter for the left and right buttons (pure state machine).
///
/// A release is held back for `click_fix_ms`. If the same button goes down again
/// inside that time it was a bounce: both are dropped and the button stays held.
/// Otherwise the held release is sent when the timer fires.
#[derive(Default, Debug)]
pub struct Debounce {
    holding_up: [bool; 2],
}

#[derive(Debug, PartialEq, Eq)]
pub enum Db {
    /// Let the event through untouched.
    Pass,
    /// Drop the event (a bounce).
    Drop,
    /// Drop the release for now and start the timer; send it when the timer fires.
    HoldUp,
}

impl Debounce {
    pub fn down(&mut self, b: usize) -> Db {
        if self.holding_up[b] {
            self.holding_up[b] = false;
            Db::Drop
        } else {
            Db::Pass
        }
    }

    pub fn up(&mut self, b: usize) -> Db {
        if self.holding_up[b] {
            // Two releases in a row should not happen, just let it through.
            Db::Pass
        } else {
            self.holding_up[b] = true;
            Db::HoldUp
        }
    }

    /// Timer fired: true means the held release must be sent now.
    pub fn timeout(&mut self, b: usize) -> bool {
        std::mem::take(&mut self.holding_up[b])
    }

    /// Releases still held (they must be sent before turning the filter off).
    pub fn flush(&mut self) -> [bool; 2] {
        std::mem::take(&mut self.holding_up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DONGLE: MouseId = MouseId {
        vid: 0x3151,
        pid: 0x3020,
    };

    #[test]
    fn parses_usb_dongle_path() {
        let p = r"\\?\HID#VID_3151&PID_3020&MI_01&Col01#8&2540b7&0&0000#{378de44c-56ef-11d1-bc8c-00a0c91405dd}";
        assert_eq!(parse_ids(p), Some(DONGLE));
    }

    #[test]
    fn parses_bluetooth_path() {
        let p = r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&0002046d_PID&b016&Col01#9&1&0000#{378de44c}";
        assert_eq!(
            parse_ids(p),
            Some(MouseId {
                vid: 0x046d,
                pid: 0xb016
            })
        );
    }

    #[test]
    fn touchpad_has_no_ids() {
        assert_eq!(parse_ids(r"\\?\HID#SYNA2BA6&Col01#4&34f88329&0&0000#{x}"), None);
        assert_eq!(parse_ids(""), None);
    }

    #[test]
    fn matching_any_or_pinned() {
        let mut s = MouseSettings::default();
        assert!(s.matches(Some(DONGLE)));
        assert!(!s.matches(None));
        s.pinned = Some(DONGLE);
        assert!(s.matches(Some(DONGLE)));
        assert!(!s.matches(Some(MouseId { vid: 1, pid: 2 })));
    }

    #[test]
    fn presence_follows_device() {
        let s = MouseSettings::default();
        let mut p = Presence::default();
        assert!(!p.live(&s)); // nothing connected yet
        assert!(p.set_connected(true, &s));
        assert!(!p.input_from(false, &s)); // touchpad moved
        assert!(p.input_from(true, &s)); // mouse moved
        assert!(!p.set_connected(false, &s)); // unplugged
    }

    #[test]
    fn replug_counts_as_using_mouse() {
        let s = MouseSettings::default();
        let mut p = Presence::default();
        p.set_connected(true, &s);
        p.input_from(false, &s);
        p.set_connected(false, &s);
        assert!(p.set_connected(true, &s));
    }

    #[test]
    fn follow_off_is_always_live() {
        let s = MouseSettings {
            follow_mouse: false,
            ..Default::default()
        };
        let mut p = Presence::default();
        assert!(p.live(&s));
        assert!(p.input_from(false, &s));
    }

    #[test]
    fn debounce_swallows_bounce_and_keeps_button_held() {
        let mut d = Debounce::default();
        assert_eq!(d.down(0), Db::Pass);
        assert_eq!(d.up(0), Db::HoldUp); // bounce release
        assert_eq!(d.down(0), Db::Drop); // bounce press
        assert!(!d.timeout(0)); // nothing to send, button still held
        assert_eq!(d.up(0), Db::HoldUp); // real release
        assert!(d.timeout(0)); // sent after the window
    }

    #[test]
    fn debounce_buttons_are_independent() {
        let mut d = Debounce::default();
        d.up(0);
        assert_eq!(d.down(1), Db::Pass);
        assert_eq!(d.flush(), [true, false]);
        assert_eq!(d.flush(), [false, false]);
    }

    #[test]
    fn sanitize_caps_click_fix() {
        let mut s = MouseSettings {
            click_fix_ms: 500,
            pinned_name: "x".into(),
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.click_fix_ms, CLICK_FIX_MAX_MS);
        assert!(s.pinned_name.is_empty());
    }
}
