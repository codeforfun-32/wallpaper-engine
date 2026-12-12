//! Runs in the background: puts mpv behind the desktop icons and controls it.
use crate::config::{self, Config};
use serde_json::{json, Value};
use std::{io::Write, process::{Child, Command}, ptr::null, thread::sleep, time::Duration};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::Power::*, System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::*,
};

const PIPE: &str = r"\\.\pipe\wallpaper_engine_mpv";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Find the hidden window that sits between the wallpaper and the desktop icons.
unsafe fn desktop_host() -> HWND {
    let progman = FindWindowW(wide("Progman").as_ptr(), null());
    let mut r = 0usize;
    SendMessageTimeoutW(progman, 0x052C, 0, 0, SMTO_NORMAL, 1000, &mut r);

    // Newer Windows 11: WorkerW is inside Progman.
    let inner = FindWindowExW(progman, std::ptr::null_mut(), wide("WorkerW").as_ptr(), null());
    if !inner.is_null() {
        return inner;
    }
    // Windows 10 and older Windows 11.
    unsafe extern "system" fn find(top: HWND, out: LPARAM) -> BOOL {
        let icons = FindWindowExW(top, std::ptr::null_mut(), wide("SHELLDLL_DefView").as_ptr(), null());
        if !icons.is_null() {
            *(out as *mut HWND) = FindWindowExW(std::ptr::null_mut(), top, wide("WorkerW").as_ptr(), null());
        }
        1
    }
    let mut host: HWND = std::ptr::null_mut();
    EnumWindows(Some(find), &mut host as *mut HWND as LPARAM);
    host
}

/// Is the app in front maximized or full screen?
unsafe fn covered() -> bool {
    let w = GetForegroundWindow();
    if w.is_null() || IsIconic(w) != 0 {
        return false;
    }
    let mut name = [0u16; 64];
    let n = GetClassNameW(w, name.as_mut_ptr(), 64);
    let class = String::from_utf16_lossy(&name[..n as usize]);
    if ["Progman", "WorkerW", "Shell_TrayWnd"].contains(&class.as_str()) {
        return false;
    }
    if IsZoomed(w) != 0 {
        return true;
    }
    let mut r: RECT = std::mem::zeroed();
    let mut m: MONITORINFO = std::mem::zeroed();
    m.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    GetWindowRect(w, &mut r);
    GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut m);
    let s = m.rcMonitor;
    r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
}

unsafe fn on_battery() -> bool {
    let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
    GetSystemPowerStatus(&mut s) != 0 && s.ACLineStatus == 0
}

fn send(commands: &[Value]) -> bool {
    let Ok(mut pipe) = std::fs::OpenOptions::new().write(true).open(PIPE) else { return false };
    commands.iter().all(|c| writeln!(pipe, "{}", json!({ "command": c })).is_ok())
}

fn settings(c: &Config, paused: bool) -> Vec<Value> {
    let set = |k: &str, v: Value| json!(["set_property", k, v]);
    vec![
        set("pause", json!(paused)),
        set("speed", json!(c.speed / 100.0)),
        set("brightness", json!(c.brightness.round() as i32)),
        set("contrast", json!(c.contrast.round() as i32)),
        set("saturation", json!(c.saturation.round() as i32)),
        set("hue", json!(c.hue.round() as i32)),
        set("volume", json!(c.volume)),
        set("panscan", json!(if c.fit == 0 { 1.0 } else { 0.0 })),
        set("keepaspect", json!(c.fit != 2)),
    ]
}

fn start_mpv(host: HWND, file: &str) -> std::io::Result<Child> {
    Command::new(crate::mpv_path())
        .arg(format!("--wid={}", host as isize))
        .arg(format!("--input-ipc-server={PIPE}"))
        .args(["--no-config", "--idle=yes", "--force-window=yes", "--loop-file=inf",
               "--image-display-duration=inf", "--hwdec=auto-safe", "--no-osc",
               "--no-input-default-bindings", "--volume=0", "--"])
        .arg(file)
        .spawn()
}

pub fn run() {
    unsafe {
        // Only one engine at a time.
        CreateMutexW(null(), 0, wide("wallpaper_engine_running").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        SetProcessDPIAware();
    }
    let mut mpv: Option<Child> = None;
    let mut file = String::new();
    let mut last: Option<(Config, bool)> = None;

    loop {
        let Some(c) = config::try_load().or_else(|| last.as_ref().map(|l| l.0.clone())) else {
            sleep(Duration::from_millis(300));
            continue;
        };
        if !c.enabled {
            break;
        }
        // Restart mpv if it closed (for example, Explorer restarted).
        if mpv.as_mut().is_none_or(|m| !matches!(m.try_wait(), Ok(None))) {
            let host = unsafe { desktop_host() };
            mpv = if host.is_null() { None } else { start_mpv(host, &c.file).ok() };
            file = c.file.clone();
            last = None;
            sleep(Duration::from_millis(500));
        }
        if c.file != file && send(&[json!(["loadfile", c.file])]) {
            file = c.file.clone();
        }
        let paused = unsafe { (c.pause_covered && covered()) || (c.pause_battery && on_battery()) };
        let now = (c, paused);
        if last.as_ref() != Some(&now) && send(&settings(&now.0, paused)) {
            last = Some(now);
        }
        sleep(Duration::from_millis(300));
    }
    if let Some(mut m) = mpv {
        let _ = m.kill();
        let _ = m.wait();
    }
}
