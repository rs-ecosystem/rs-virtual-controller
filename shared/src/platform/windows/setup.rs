//! Installing drivers and starting with Windows.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

use windows_registry::CURRENT_USER;

use super::super::Driver;
use crate::domain::settings::Language;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Written by the installer, with the language that the player picked there as a Windows number.
const INSTALLATION: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RsVirtualController";
const RUN_VALUE: &str = "RsVirtualController";
const CREATE_NEW_CONSOLE: u32 = 0x10;

/// Installs through winget in a visible window, which verifies the download and lets the user
/// read and accept the terms. Falls back to the official download page.
pub fn install(driver: Driver) {
    let (id, page) = match driver {
        Driver::VirtualPad => (
            "ViGEm.ViGEmBus",
            "https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0",
        ),
        Driver::HidHide => (
            "Nefarius.HidHide",
            "https://github.com/nefarius/HidHide/releases/latest",
        ),
    };
    let winget = std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join(r"Microsoft\WindowsApps\winget.exe"));
    // `exists` follows the link, which Windows refuses for app aliases; the link itself is what matters.
    if winget.is_some_and(|w| w.symlink_metadata().is_ok()) {
        let started = Command::new("cmd.exe")
            .args([
                "/k", "winget", "install", "--exact", "--id", id, "--source", "winget",
            ])
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn();
        if started.is_ok() {
            return;
        }
    }
    let _ = Command::new("explorer.exe").arg(page).spawn();
}

fn run_command() -> Option<String> {
    Some(format!(
        "\"{}\" --minimized",
        std::env::current_exe().ok()?.display()
    ))
}

#[must_use]
pub fn autostart() -> bool {
    let saved = CURRENT_USER
        .open(RUN)
        .and_then(|k| k.get_string(RUN_VALUE))
        .ok();
    saved.is_some() && saved == run_command()
}

pub fn set_autostart(on: bool) {
    let Ok(key) = CURRENT_USER.create(RUN) else {
        return;
    };
    if on {
        if let Some(command) = run_command() {
            let _ = key.set_string(RUN_VALUE, &command);
        }
    } else {
        let _ = key.remove_value(RUN_VALUE);
    }
}

#[must_use]
pub fn installed_language() -> Option<Language> {
    let number = CURRENT_USER
        .open(INSTALLATION)
        .and_then(|k| k.get_string("Language"))
        .ok()?;
    match number.as_str() {
        "1033" => Some(Language::English),
        "1057" => Some(Language::Indonesian),
        "2052" => Some(Language::Chinese),
        "1041" => Some(Language::Japanese),
        _ => None,
    }
}

/// The installer puts it beside the program.
fn uninstaller() -> Option<PathBuf> {
    let path = std::env::current_exe()
        .ok()?
        .with_file_name("Uninstall.exe");
    path.exists().then_some(path)
}

#[must_use]
pub fn can_uninstall() -> bool {
    uninstaller().is_some()
}

pub fn uninstall() {
    if let Some(program) = uninstaller() {
        // Started elsewhere, because Windows does not remove a folder that a program works in.
        let _ = Command::new(program)
            .current_dir(std::env::temp_dir())
            .spawn();
    }
}
