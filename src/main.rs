#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(not(windows))]
compile_error!("This wallpaper engine only works on Windows.");

mod config;
mod engine;

use slint::ComponentHandle;
use std::{cell::RefCell, path::PathBuf, process::Command, rc::Rc};

slint::include_modules!();

/// mpv.exe next to this program if present, otherwise the one installed on the PC.
pub fn mpv_path() -> PathBuf {
    let local = std::env::current_exe().ok().map(|p| p.with_file_name("mpv.exe"));
    local.filter(|p| p.exists()).unwrap_or_else(|| "mpv".into())
}

fn show(ui: &App, c: &config::Config) {
    ui.set_file(c.file.as_str().into());
    ui.set_fit(c.fit);
    ui.set_speed(c.speed);
    ui.set_brightness(c.brightness);
    ui.set_contrast(c.contrast);
    ui.set_saturation(c.saturation);
    ui.set_hue(c.hue);
    ui.set_volume(c.volume);
    ui.set_pause_covered(c.pause_covered);
    ui.set_pause_battery(c.pause_battery);
    ui.set_autostart(c.autostart);
}

fn read(ui: &App, c: &mut config::Config) {
    c.fit = ui.get_fit();
    c.speed = ui.get_speed();
    c.brightness = ui.get_brightness();
    c.contrast = ui.get_contrast();
    c.saturation = ui.get_saturation();
    c.hue = ui.get_hue();
    c.volume = ui.get_volume();
    c.pause_covered = ui.get_pause_covered();
    c.pause_battery = ui.get_pause_battery();
    c.autostart = ui.get_autostart();
}

fn start_engine() -> std::io::Result<()> {
    Command::new(std::env::current_exe()?).arg("--engine").spawn().map(|_| ())
}

fn set_autostart(on: bool) -> bool {
    use std::os::windows::process::CommandExt;
    let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let mut reg = Command::new("reg");
    reg.creation_flags(0x0800_0000); // no console window
    if on {
        let Ok(exe) = std::env::current_exe() else { return false };
        let run = format!("\"{}\" --engine", exe.display());
        reg.args(["add", key, "/v", "WallpaperEngine", "/d", &run, "/f"]);
    } else {
        reg.args(["delete", key, "/v", "WallpaperEngine", "/f"]);
    }
    reg.status().is_ok_and(|s| s.success())
}

fn main() -> Result<(), slint::PlatformError> {
    if std::env::args().any(|a| a == "--engine") {
        engine::run();
        return Ok(());
    }
    let ui = App::new()?;
    let cfg = Rc::new(RefCell::new(config::try_load().unwrap_or_default()));
    show(&ui, &cfg.borrow());
    if cfg.borrow().enabled {
        let _ = start_engine();
    }

    // Every button does its change, then saves. The engine picks up the saved file.
    macro_rules! on {
        ($event:ident, |$u:ident, $c:ident| $body:block) => {{
            let (weak, cfg) = (ui.as_weak(), cfg.clone());
            ui.$event(move || {
                let $u = weak.unwrap();
                let mut $c = cfg.borrow_mut();
                $body
                if let Err(e) = config::save(&$c) {
                    $u.set_status(format!("Could not save: {e}").into());
                }
            });
        }};
    }

    on!(on_changed, |ui, c| { read(&ui, &mut c); });
    on!(on_reset, |ui, c| {
        let d = config::Config::default();
        (c.fit, c.speed, c.brightness, c.contrast) = (d.fit, d.speed, d.brightness, d.contrast);
        (c.saturation, c.hue, c.volume) = (d.saturation, d.hue, d.volume);
        show(&ui, &c);
    });
    on!(on_choose, |ui, c| {
        let types = ["mp4", "mkv", "webm", "mov", "avi", "gif", "jpg", "jpeg", "png"];
        if let Some(f) = rfd::FileDialog::new().add_filter("Wallpapers", &types).pick_file() {
            c.file = f.display().to_string();
            ui.set_file(c.file.as_str().into());
        }
    });
    on!(on_start, |ui, c| {
        use std::os::windows::process::CommandExt;
        let found = Command::new(mpv_path()).arg("--version").creation_flags(0x0800_0000).output().is_ok();
        if c.file.is_empty() {
            ui.set_status("Choose a file first.".into());
        } else if !found {
            ui.set_status("mpv.exe not found. Put it in the same folder as this program.".into());
        } else {
            c.enabled = true;
            // Save before the engine starts so it sees "enabled".
            let ok = config::save(&c).is_ok() && start_engine().is_ok();
            ui.set_status(if ok { "Wallpaper running." } else { "Could not start." }.into());
        }
    });
    on!(on_stop, |ui, c| {
        c.enabled = false;
        ui.set_status("Stopped.".into());
    });
    on!(on_autostart_changed, |ui, c| {
        let want = ui.get_autostart();
        if set_autostart(want) {
            c.autostart = want;
        } else {
            ui.set_autostart(c.autostart);
            ui.set_status("Could not change the startup setting.".into());
        }
    });

    ui.run()
}
