//! Windows system calls used by both the tray app and the settings window.
//!
//! Everything here is session-only: nothing is written to the registry, so a
//! reboot or log off always brings back your normal Windows mouse settings.

use crate::config::Profile;
use crate::device::{parse_ids, MouseId};
use crate::engine::Tone;
use std::ffi::c_void;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::Debug::Beep;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetDoubleClickTime, SwapMouseButton};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetSystemMetrics, PostMessageW, SystemParametersInfoW, SM_SWAPBUTTON,
    SPI_GETMOUSE, SPI_GETMOUSESPEED, SPI_GETWHEELSCROLLLINES, SPI_SETDOUBLECLICKTIME, SPI_SETMOUSE,
    SPI_SETMOUSESPEED, SPI_SETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_APP,
};

/// Sent by the settings window to the tray app after saving.
pub const WM_RELOAD: u32 = WM_APP + 4;

/// Window class of the hidden tray window (the settings app looks it up by this name).
pub fn tray_class() -> PCWSTR {
    w!("MouseHelperTrayWnd")
}

// No UPDATEINIFILE, so changes are not saved to the user profile.
const NO_FLAGS: SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);

/// The user's real Windows settings, captured at startup and put back on exit.
#[derive(Clone, Copy, Debug)]
pub struct Originals {
    speed: u8,
    accel: [i32; 3],
    double_click_ms: u32,
    swapped: bool,
    scroll_lines: u32,
}

pub fn snapshot() -> Originals {
    let mut speed: i32 = 10;
    let mut accel = [0i32; 3];
    let mut lines: u32 = 3;
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETMOUSESPEED,
            0,
            Some(&mut speed as *mut i32 as *mut c_void),
            NO_FLAGS,
        );
        let _ = SystemParametersInfoW(
            SPI_GETMOUSE,
            0,
            Some(accel.as_mut_ptr() as *mut c_void),
            NO_FLAGS,
        );
        let _ = SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some(&mut lines as *mut u32 as *mut c_void),
            NO_FLAGS,
        );
        Originals {
            speed: speed.clamp(1, 20) as u8,
            accel,
            double_click_ms: GetDoubleClickTime(),
            swapped: GetSystemMetrics(SM_SWAPBUTTON) != 0,
            scroll_lines: lines,
        }
    }
}

/// Pointer speed, 1 to 20. For this setting the value is passed in the pointer itself.
pub fn set_pointer_speed(level: u8) {
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETMOUSESPEED,
            0,
            Some(level.clamp(1, 20) as usize as *mut c_void),
            NO_FLAGS,
        );
    }
}

fn set_accel(mut values: [i32; 3]) {
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETMOUSE,
            0,
            Some(values.as_mut_ptr() as *mut c_void),
            NO_FLAGS,
        );
    }
}

fn set_double_click(ms: u32) {
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETDOUBLECLICKTIME, ms, None, NO_FLAGS);
    }
}

fn set_scroll_lines(lines: u32) {
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETWHEELSCROLLLINES, lines, None, NO_FLAGS);
    }
}

fn set_swap(swap: bool) {
    unsafe {
        let _ = SwapMouseButton(swap);
    }
}

/// Apply all settings of a profile.
pub fn apply_profile(p: &Profile, speed: u8, orig: &Originals) {
    set_pointer_speed(speed);
    let accel = if p.enhance_precision {
        if orig.accel[2] != 0 {
            orig.accel
        } else {
            [6, 10, 1] // the Windows default for "Enhance pointer precision"
        }
    } else {
        [0, 0, 0]
    };
    set_accel(accel);
    set_double_click(p.double_click_ms);
    set_scroll_lines(p.scroll_lines);
    set_swap(p.swap_buttons);
}

/// Put the user's original Windows settings back.
pub fn restore(orig: &Originals) {
    set_pointer_speed(orig.speed);
    set_accel(orig.accel);
    set_double_click(orig.double_click_ms);
    set_scroll_lines(orig.scroll_lines);
    set_swap(orig.swapped);
}

/// Short beep on its own thread so the message loop never waits for it.
pub fn beep(tone: Tone) {
    let freq = match tone {
        Tone::Up => 1100,
        Tone::Down => 600,
        Tone::Neutral => 850,
    };
    std::thread::spawn(move || unsafe {
        let _ = Beep(freq, 40);
    });
}

/// Ask the running tray app to reload config.json. Returns false if it is not running.
pub fn notify_tray_reload() -> bool {
    unsafe {
        match FindWindowW(tray_class(), PCWSTR::null()) {
            Ok(hwnd) => PostMessageW(Some(hwnd), WM_RELOAD, WPARAM(0), LPARAM(0)).is_ok(),
            Err(_) => false,
        }
    }
}

// ---------------------------------------------------------------- mice

/// One connected mouse, as Windows raw input sees it.
#[derive(Clone, Debug)]
pub struct MouseDevice {
    /// Raw input handle (matches `RAWINPUTHEADER::hDevice`).
    pub handle: isize,
    /// None for built-in devices such as the touchpad.
    pub ids: Option<MouseId>,
    pub path: String,
}

/// Every mouse-type device Windows currently knows about (touchpad included).
pub fn list_mice() -> Vec<MouseDevice> {
    use windows::Win32::UI::Input::{
        GetRawInputDeviceInfoW, GetRawInputDeviceList, RAWINPUTDEVICELIST, RIDI_DEVICENAME,
        RIM_TYPEMOUSE,
    };
    let item = std::mem::size_of::<RAWINPUTDEVICELIST>() as u32;
    let mut count = 0u32;
    unsafe {
        if GetRawInputDeviceList(None, &mut count, item) == u32::MAX || count == 0 {
            return Vec::new();
        }
        // Extra room in case a device arrives between the two calls.
        let mut list = vec![RAWINPUTDEVICELIST::default(); count as usize + 4];
        count = list.len() as u32;
        let got = GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut count, item);
        if got == u32::MAX {
            return Vec::new();
        }
        list.truncate(got as usize);

        let mut out = Vec::new();
        for d in list.iter().filter(|d| d.dwType == RIM_TYPEMOUSE) {
            let mut len = 0u32;
            GetRawInputDeviceInfoW(Some(d.hDevice), RIDI_DEVICENAME, None, &mut len);
            let mut buf = vec![0u16; len as usize + 1];
            let n = GetRawInputDeviceInfoW(
                Some(d.hDevice),
                RIDI_DEVICENAME,
                Some(buf.as_mut_ptr() as *mut c_void),
                &mut len,
            );
            if n == u32::MAX {
                continue;
            }
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let path = String::from_utf16_lossy(&buf[..end]);
            out.push(MouseDevice {
                handle: d.hDevice.0 as isize,
                ids: parse_ids(&path),
                path,
            });
        }
        out
    }
}

/// Product name a mouse reports over USB, e.g. "2.4G Wireless Receiver".
pub fn product_name(path: &str) -> Option<String> {
    use windows::Win32::Devices::HumanInterfaceDevice::HidD_GetProductString;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    let wpath: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        // Access 0: we only ask for the name, Windows keeps the mouse itself.
        let h = CreateFileW(
            PCWSTR(wpath.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        let mut buf = [0u16; 128];
        let ok = HidD_GetProductString(h, buf.as_mut_ptr() as *mut c_void, (buf.len() * 2) as u32);
        let _ = CloseHandle(h);
        if ok == 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let name = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        (!name.is_empty()).then_some(name)
    }
}

/// Connected external mice, one entry per USB id, with a readable name.
pub fn external_mice() -> Vec<(MouseId, String)> {
    let mut out: Vec<(MouseId, String)> = Vec::new();
    for d in list_mice() {
        let Some(id) = d.ids else { continue };
        if out.iter().any(|(i, _)| *i == id) {
            continue;
        }
        let name = product_name(&d.path).unwrap_or_else(|| "USB / Bluetooth mouse".to_string());
        out.push((id, name));
    }
    out
}

/// Send a left (0) or right (1) button release, used by the click chatter fix.
pub fn send_button_up(button: usize) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTUP,
        MOUSEINPUT,
    };
    let flags = if button == 0 {
        MOUSEEVENTF_LEFTUP
    } else {
        MOUSEEVENTF_RIGHTUP
    };
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

/// Is the tray app running? (The settings window shows this in its header.)
pub fn tray_running() -> bool {
    unsafe { FindWindowW(tray_class(), PCWSTR::null()).is_ok() }
}

/// Local hour, 0 to 23 (for the "Good evening" greeting).
pub fn local_hour() -> u16 {
    unsafe { windows::Win32::System::SystemInformation::GetLocalTime().wHour }
}
