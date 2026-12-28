//! Opening the app at login, through an agent of the player.

use std::path::{Path, PathBuf};
use std::process::Command;

const LABEL: &str = "com.rsvirtualcontroller.app.login";

fn agent() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(format!("Library/LaunchAgents/{LABEL}.plist")))
}

/// The app this runs in. There is none while developing.
fn bundle() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    program
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf)
}

fn content(bundle: &Path) -> String {
    let path = bundle
        .display()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>/usr/bin/open</string><string>-g</string><string>-a</string><string>{path}</string>
    <string>--args</string><string>--minimized</string>
  </array>
  <key>RunAtLoad</key><true/>
</dict>
</plist>
"#
    )
}

#[must_use]
pub fn autostart() -> bool {
    let saved = agent().and_then(|a| std::fs::read_to_string(a).ok());
    saved.is_some() && saved == bundle().map(|b| content(&b))
}

/// Takes effect at the next login.
pub fn set_autostart(on: bool) {
    let Some(agent) = agent() else { return };
    if !on {
        let _ = std::fs::remove_file(agent);
        return;
    }
    let Some(bundle) = bundle() else { return };
    if let Some(folder) = agent.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if std::fs::write(&agent, content(&bundle)).is_ok() {
        // The player may have switched it off in the system settings before.
        // SAFETY: only asks for a number.
        let user = unsafe { getuid() };
        let _ = Command::new("/bin/launchctl")
            .args(["enable", &format!("gui/{user}/{LABEL}")])
            .status();
    }
}

unsafe extern "C" {
    fn getuid() -> u32;
}
