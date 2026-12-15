//! The always-running tray process.
//!
//! One hidden window, one tray icon and one low-level mouse hook. The hook only
//! looks at the side buttons and left/right click and posts a message, so it adds
//! almost nothing to mouse latency. All real work happens in the message loop.
//!
//! Raw input tells us which device is moving (your mouse or the touchpad) and when
//! a mouse is plugged in or out. The profile is only applied while your mouse is
//! the one in use; otherwise the normal Windows settings are back.

use mousehelper::config::{ButtonMap, Config};
use mousehelper::device::{Db, Debounce, Presence};
use mousehelper::engine::{Effect, Engine};
use mousehelper::input::{Btn, PressTracker, Step};
use mousehelper::win::{self, Originals, WM_RELOAD};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, ERROR_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RID_HEADER,
};
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_BTN: u32 = WM_APP + 1; // wparam = XBUTTON1 or XBUTTON2
const WM_ADS: u32 = WM_APP + 2; // wparam = 1 down, 0 up
const WM_TRAY: u32 = WM_APP + 3; // tray icon mouse events

const ID_SETTINGS: usize = 1;
const ID_EXIT: usize = 2;
const ID_PROFILE_BASE: usize = 100;

const TIMER_BACK: usize = 1;
const TIMER_FORWARD: usize = 2;
const TIMER_CLICK_LEFT: usize = 3; // click chatter fix, held release of left
const TIMER_CLICK_RIGHT: usize = 4;
const TRAY_UID: u32 = 1;

// Shared with the mouse hook (which must stay tiny and lock free).
static MAIN_HWND: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static BACK_MAPPED: AtomicBool = AtomicBool::new(false);
static FORWARD_MAPPED: AtomicBool = AtomicBool::new(false);
static ADS_WATCH: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
/// The profile is in effect (your mouse is connected and in use).
static LIVE: AtomicBool = AtomicBool::new(false);
/// Click chatter fix window in ms, 0 = off.
static CLICK_FIX_MS: AtomicU32 = AtomicU32::new(0);
/// The MouseHelper logo, loaded once from the exe's resources.
static ICON: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

struct App {
    engine: Engine,
    tracker: PressTracker,
    orig: Originals,
    saved_active: usize,
    presence: Presence,
    /// Raw input handles of the connected devices that count as "your mouse".
    mouse_handles: Vec<isize>,
    /// Device that sent the last raw input (so repeated moves cost one compare).
    last_device: Option<isize>,
    live: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    // Owned by the mouse hook (same thread), kept apart from APP so the hook never
    // has to wait for a borrow.
    static DEBOUNCE: RefCell<Debounce> = RefCell::new(Debounce::default());
    static HOOK_SKIP_UP: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
}

/// Run `f` on the app state. Skips (returns None) if the state is already borrowed.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| match cell.try_borrow_mut() {
        Ok(mut guard) => guard.as_mut().map(f),
        Err(_) => None,
    })
}

fn main_hwnd() -> HWND {
    HWND(MAIN_HWND.load(Ordering::Relaxed))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_wide(dst: &mut [u16], s: &str) {
    let mut i = 0;
    for u in s.encode_utf16().take(dst.len() - 1) {
        dst[i] = u;
        i += 1;
    }
    dst[i] = 0;
}

// ---------------------------------------------------------------- tray icon

fn tray_data(hwnd: HWND, tip: &str) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = TRAY_UID;
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = WM_TRAY;
    n.hIcon = HICON(ICON.load(Ordering::Relaxed));
    copy_wide(&mut n.szTip, tip);
    n
}

fn add_tray_icon(tip: &str) {
    let data = tray_data(main_hwnd(), tip);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &data);
    }
}

fn update_tip(tip: &str) {
    let data = tray_data(main_hwnd(), tip);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

fn remove_tray_icon() {
    let data = tray_data(main_hwnd(), "");
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

/// The embedded logo at the tray's size (falls back to the default Windows icon).
fn load_app_icon(hinst: HINSTANCE) -> HICON {
    unsafe {
        // Resource id 1, see assets/mousehelper.rc.
        let loaded = LoadImageW(
            Some(hinst),
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        );
        match loaded {
            Ok(h) => HICON(h.0),
            Err(_) => LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
        }
    }
}

// ---------------------------------------------------------------- effects

fn timer_id(btn: Btn) -> usize {
    match btn {
        Btn::Back => TIMER_BACK,
        Btn::Forward => TIMER_FORWARD,
    }
}

fn start_timer(btn: Btn, ms: u32) {
    unsafe {
        SetTimer(Some(main_hwnd()), timer_id(btn), ms, None);
    }
}

fn kill_timer(btn: Btn) {
    unsafe {
        let _ = KillTimer(Some(main_hwnd()), timer_id(btn));
    }
}

fn button_map(app: &App, btn: Btn) -> ButtonMap {
    match btn {
        Btn::Back => app.engine.profile().side_back,
        Btn::Forward => app.engine.profile().side_forward,
    }
}

fn sync_shared(app: &App) {
    let p = app.engine.profile();
    BACK_MAPPED.store(p.side_back.is_mapped(), Ordering::Relaxed);
    FORWARD_MAPPED.store(p.side_forward.is_mapped(), Ordering::Relaxed);
    ADS_WATCH.store(
        app.engine.ads_on() || app.engine.aiming(),
        Ordering::Relaxed,
    );
    // Swapped buttons would make the re-sent release hit the wrong button.
    let fix = if p.swap_buttons {
        0
    } else {
        app.engine.config().mouse.click_fix_ms
    };
    CLICK_FIX_MS.store(fix, Ordering::Relaxed);
    if fix == 0 {
        flush_held_clicks();
    }
}

/// Send any release the chatter fix is still holding back.
fn flush_held_clicks() {
    let held = DEBOUNCE.with(|d| d.borrow_mut().flush());
    for (b, held) in held.into_iter().enumerate() {
        if held {
            unsafe {
                let _ = KillTimer(Some(main_hwnd()), TIMER_CLICK_LEFT + b);
            }
            win::send_button_up(b);
        }
    }
}

fn tip(app: &App) -> String {
    let mut t = app.engine.tip();
    if app.engine.config().mouse.follow_mouse {
        if !app.presence.connected() {
            t.push_str(" | no mouse");
        } else if !app.live {
            t.push_str(" | touchpad");
        }
    }
    // The tooltip holds 127 characters.
    t.chars().take(127).collect()
}

/// Turn the profile on (your mouse is in use) or off (normal Windows settings).
fn set_live(app: &mut App, live: bool) {
    if live == app.live {
        return;
    }
    app.live = live;
    LIVE.store(live, Ordering::Relaxed);
    if live {
        win::apply_profile(app.engine.profile(), app.engine.speed(), &app.orig);
    } else {
        let _ = app.engine.ads_up();
        flush_held_clicks();
        win::restore(&app.orig);
    }
    app.tracker.cancel_all();
    kill_timer(Btn::Back);
    kill_timer(Btn::Forward);
    sync_shared(app);
    update_tip(&tip(app));
}

/// Look at which mice are connected now.
fn rescan_devices(app: &mut App) {
    let settings = &app.engine.config().mouse;
    app.mouse_handles = win::list_mice()
        .into_iter()
        .filter(|d| settings.matches(d.ids))
        .map(|d| d.handle)
        .collect();
    app.last_device = None;
    let live = app
        .presence
        .set_connected(!app.mouse_handles.is_empty(), settings);
    set_live(app, live);
}

fn run_effects(app: &mut App, effects: Vec<Effect>, refresh_tip: bool) {
    for fx in effects {
        match fx {
            Effect::ApplyAll => {
                if app.live {
                    win::apply_profile(app.engine.profile(), app.engine.speed(), &app.orig);
                }
                app.tracker.cancel_all();
                kill_timer(Btn::Back);
                kill_timer(Btn::Forward);
            }
            Effect::SetSpeed(s) => {
                if app.live {
                    win::set_pointer_speed(s)
                }
            }
            Effect::Feedback(t) => {
                if app.engine.config().sound_feedback {
                    win::beep(t);
                }
            }
        }
    }
    sync_shared(app);
    if refresh_tip {
        update_tip(&tip(app));
    }
    // Remember the active profile across restarts.
    if app.engine.active_index() != app.saved_active {
        app.saved_active = app.engine.active_index();
        let mut cfg = app.engine.config().clone();
        cfg.active = app.saved_active;
        let _ = cfg.save();
    }
}

// ---------------------------------------------------------------- mouse hook

fn post(msg: u32, wparam: usize) {
    unsafe {
        let _ = PostMessageW(Some(main_hwnd()), msg, WPARAM(wparam), LPARAM(0));
    }
}

/// Click chatter fix for one left/right event. Returns true to drop the event.
fn debounce(msg: u32, info: &MSLLHOOKSTRUCT) -> bool {
    let fix = CLICK_FIX_MS.load(Ordering::Relaxed);
    if fix == 0 || info.flags & LLMHF_INJECTED != 0 {
        return false;
    }
    let (b, down) = match msg {
        WM_LBUTTONDOWN => (0, true),
        WM_LBUTTONUP => (0, false),
        WM_RBUTTONDOWN => (1, true),
        WM_RBUTTONUP => (1, false),
        _ => return false,
    };
    let step = DEBOUNCE.with(|d| {
        let mut d = d.borrow_mut();
        if down {
            d.down(b)
        } else {
            d.up(b)
        }
    });
    match step {
        Db::Pass => false,
        Db::Drop => {
            unsafe {
                let _ = KillTimer(Some(main_hwnd()), TIMER_CLICK_LEFT + b);
            }
            true
        }
        Db::HoldUp => {
            unsafe {
                SetTimer(Some(main_hwnd()), TIMER_CLICK_LEFT + b, fix, None);
            }
            true
        }
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == 0 && LIVE.load(Ordering::Relaxed) {
        let msg = wparam.0 as u32;
        let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        if debounce(msg, info) {
            return LRESULT(1);
        }
        match msg {
            WM_XBUTTONDOWN | WM_XBUTTONUP => {
                let which = (info.mouseData >> 16) as u16;
                let mapped = match which {
                    XBUTTON1 => BACK_MAPPED.load(Ordering::Relaxed),
                    XBUTTON2 => FORWARD_MAPPED.load(Ordering::Relaxed),
                    _ => false,
                };
                if mapped {
                    if msg == WM_XBUTTONDOWN {
                        post(WM_BTN, which as usize);
                    }
                    // Swallow it so the game never sees the side button.
                    return LRESULT(1);
                }
            }
            WM_RBUTTONDOWN | WM_RBUTTONUP
                if ADS_WATCH.load(Ordering::Relaxed) => {
                    post(WM_ADS, (msg == WM_RBUTTONDOWN) as usize);
                }
            _ => {}
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

// ---------------------------------------------------------------- message handlers

fn on_button(which: u16) {
    let btn = if which == XBUTTON1 {
        Btn::Back
    } else if which == XBUTTON2 {
        Btn::Forward
    } else {
        return;
    };
    with_app(|app| {
        let map = button_map(app, btn);
        match app.tracker.on_press(btn, &map) {
            Step::Fire(action) => {
                kill_timer(btn);
                let fx = app.engine.do_action(action);
                run_effects(app, fx, true);
            }
            Step::StartTimer => start_timer(btn, app.engine.config().double_press_ms),
            Step::Ignore => {}
        }
    });
}

fn on_timer(id: usize) {
    if id == TIMER_CLICK_LEFT || id == TIMER_CLICK_RIGHT {
        let b = id - TIMER_CLICK_LEFT;
        unsafe {
            let _ = KillTimer(Some(main_hwnd()), id);
        }
        if DEBOUNCE.with(|d| d.borrow_mut().timeout(b)) {
            win::send_button_up(b);
        }
        return;
    }
    let btn = match id {
        TIMER_BACK => Btn::Back,
        TIMER_FORWARD => Btn::Forward,
        _ => return,
    };
    kill_timer(btn);
    with_app(|app| {
        let map = button_map(app, btn);
        if let Some(action) = app.tracker.on_timeout(btn, &map) {
            let fx = app.engine.do_action(action);
            run_effects(app, fx, true);
        }
    });
}

fn on_ads(down: bool) {
    with_app(|app| {
        let fx = if down {
            app.engine.ads_down()
        } else {
            app.engine.ads_up()
        };
        // No tooltip refresh here: keep right click as cheap as possible.
        run_effects(app, fx, false);
    });
}

fn on_reload() {
    let cfg = Config::load();
    with_app(|app| {
        let fx = app.engine.reload(cfg);
        app.saved_active = app.engine.active_index();
        run_effects(app, fx, true);
        // The chosen mouse may have changed.
        rescan_devices(app);
    });
}

/// Raw input from any mouse-type device: switch on the profile only for your mouse.
fn on_raw_input(lparam: LPARAM) {
    let mut header = RAWINPUTHEADER::default();
    let mut size = std::mem::size_of::<RAWINPUTHEADER>() as u32;
    let got = unsafe {
        GetRawInputData(
            HRAWINPUT(lparam.0 as *mut c_void),
            RID_HEADER,
            Some(&mut header as *mut _ as *mut c_void),
            &mut size,
            std::mem::size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if got == u32::MAX {
        return;
    }
    let device = header.hDevice.0 as isize;
    with_app(|app| {
        if app.last_device == Some(device) {
            return; // same device as last time: nothing to do
        }
        app.last_device = Some(device);
        let is_mouse = app.mouse_handles.contains(&device);
        let live = app.presence.input_from(is_mouse, &app.engine.config().mouse);
        set_live(app, live);
    });
}

fn register_raw_input(hwnd: HWND) {
    let dev = RAWINPUTDEVICE {
        usUsagePage: 0x01, // generic desktop
        usUsage: 0x02,     // mouse
        dwFlags: RIDEV_INPUTSINK | RIDEV_DEVNOTIFY,
        hwndTarget: hwnd,
    };
    unsafe {
        let _ = RegisterRawInputDevices(&[dev], std::mem::size_of::<RAWINPUTDEVICE>() as u32);
    }
}

fn open_settings() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe.with_file_name("mousehelper-settings.exe")).spawn();
    }
}

fn show_menu(hwnd: HWND) {
    // Copy what we need, then release the borrow: the menu runs its own message loop.
    let Some((names, active)) = with_app(|app| {
        let names: Vec<String> = app
            .engine
            .config()
            .profiles
            .iter()
            .map(|p| p.name.clone())
            .collect();
        (names, app.engine.active_index())
    }) else {
        return;
    };

    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        for (i, name) in names.iter().enumerate() {
            let mut flags = MF_STRING;
            if i == active {
                flags |= MF_CHECKED;
            }
            let text = wide(name);
            let _ = AppendMenuW(menu, flags, ID_PROFILE_BASE + i, PCWSTR(text.as_ptr()));
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, ID_SETTINGS, w!("Settings..."));
        let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, w!("Exit"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        )
        .0 as usize;
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);

        match cmd {
            0 => {}
            ID_SETTINGS => open_settings(),
            ID_EXIT => {
                let _ = DestroyWindow(hwnd);
            }
            c if c >= ID_PROFILE_BASE => {
                with_app(|app| {
                    let fx = app.engine.select(c - ID_PROFILE_BASE);
                    run_effects(app, fx, true);
                });
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Explorer restarted: the tray icon is gone, add it back.
    let tc = TASKBAR_CREATED.load(Ordering::Relaxed);
    if tc != 0 && msg == tc {
        let tip = with_app(|app| tip(app)).unwrap_or_else(|| "MouseHelper".to_string());
        add_tray_icon(&tip);
        return LRESULT(0);
    }

    match msg {
        WM_BTN => {
            on_button(wparam.0 as u16);
            LRESULT(0)
        }
        WM_ADS => {
            on_ads(wparam.0 != 0);
            LRESULT(0)
        }
        WM_TIMER => {
            on_timer(wparam.0);
            LRESULT(0)
        }
        WM_RELOAD => {
            on_reload();
            LRESULT(0)
        }
        WM_INPUT => {
            on_raw_input(lparam);
            // Windows needs DefWindowProc to free the raw input buffer.
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_INPUT_DEVICE_CHANGE => {
            with_app(rescan_devices);
            LRESULT(0)
        }
        WM_TRAY => {
            match (lparam.0 as u32) & 0xFFFF {
                WM_RBUTTONUP => show_menu(hwnd),
                WM_LBUTTONUP => open_settings(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

// ---------------------------------------------------------------- startup

pub fn run() {
    unsafe {
        // Only one tray app at a time. Launching it again just opens the settings.
        let _mutex = CreateMutexW(None, true, w!("Local\\MouseHelperTray"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            open_settings();
            return;
        }

        let hinst: HINSTANCE = match GetModuleHandleW(PCWSTR::null()) {
            Ok(h) => h.into(),
            Err(_) => return,
        };

        let class = win::tray_class();
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wnd_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = class;
        if RegisterClassW(&wc) == 0 {
            return;
        }

        // A normal (never shown) top level window, so the settings app can find it.
        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("MouseHelper"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst),
            None,
        ) {
            Ok(h) => h,
            Err(_) => return,
        };
        MAIN_HWND.store(hwnd.0, Ordering::Relaxed);
        ICON.store(load_app_icon(hinst).0, Ordering::Relaxed);
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::Relaxed,
        );

        let cfg = Config::load();
        let mut app = App {
            saved_active: cfg.active,
            engine: Engine::new(cfg),
            tracker: PressTracker::default(),
            orig: win::snapshot(),
            presence: Presence::default(),
            mouse_handles: Vec::new(),
            last_device: None,
            live: false,
        };
        sync_shared(&app);
        add_tray_icon(&tip(&app));
        // Applies the profile right away if your mouse is connected.
        rescan_devices(&mut app);
        APP.with(|cell| *cell.borrow_mut() = Some(app));

        register_raw_input(hwnd);
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(hook_proc), Some(hinst), 0).ok();

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if let Some(h) = hook {
            let _ = UnhookWindowsHookEx(h);
        }
        remove_tray_icon();
        // Put the user's normal Windows mouse settings back.
        flush_held_clicks();
        if let Some(app) = APP.with(|cell| cell.borrow_mut().take()) {
            win::restore(&app.orig);
        }
    }
}
