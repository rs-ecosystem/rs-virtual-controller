//! Virtual controllers through `OpenJoystickDriver`.
//!
//! macOS only lets programs with a permission from Apple create them. That app has it, and its
//! command `ojd virtual feed` publishes one for as long as it is given input: a JSON object for
//! each state goes in, and what games ask of the motors comes out.

use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;

use super::hid;
use crate::domain::output::OutputKind;
use crate::domain::problem::Problem;
use crate::domain::report::{PadReport, button};
use crate::engine::pads::{Feedback, PadFactory, VirtualPad};

pub const DOWNLOAD: &str = "https://openjoystickdriver.net/download/";
const BUNDLE: &str = "com.openjoystickdriver";
/// How it marks the controllers it creates.
const SERIAL: &str = "OpenJoystickDriver-UserSpace:";
/// Its exit codes.
const USAGE: i32 = 64;
const NOT_RUNNING: i32 = 69;
/// More than this in line means that it does not keep up, and new states wait.
const BACKLOG: usize = 2048;

/// Both are read by Apple's framework and by SDL, which is what Mac games use.
fn profile(kind: OutputKind) -> (&'static str, (u16, u16)) {
    match kind {
        OutputKind::Xbox => ("game-controller-compatible", (0x045E, 0x0B13)),
        OutputKind::PlayStation => ("in-control-compatible", (0x054C, 0x09CC)),
    }
}

/// Which virtual controllers are this app's. Reading those would feed their output back to them.
#[derive(Default)]
struct Ours {
    /// Models that have been asked for and not been seen yet.
    awaited: Vec<(u16, u16)>,
    seen: Vec<u64>,
}
static OURS: Mutex<Ours> = Mutex::new(Ours {
    awaited: Vec::new(),
    seen: Vec::new(),
});

/// The app creates others itself, for gamepads that macOS does not support. Those are the player's.
pub fn is_ours(id: u64, vendor: u16, product: u16) -> bool {
    if !hid::property(id, "SerialNumber").is_some_and(|s| s.starts_with(SERIAL)) {
        return false;
    }
    let mut ours = OURS.lock().unwrap_or_else(PoisonError::into_inner);
    if ours.seen.contains(&id) {
        return true;
    }
    let Some(i) = ours.awaited.iter().position(|m| *m == (vendor, product)) else {
        return false;
    };
    ours.awaited.remove(i);
    ours.seen.push(id);
    true
}

/// The app wherever it is.
fn find() -> Option<PathBuf> {
    let usual = [
        Some(PathBuf::from("/Applications")),
        std::env::home_dir().map(|h| h.join("Applications")),
    ];
    let found = usual
        .into_iter()
        .flatten()
        .map(|folder| folder.join("OpenJoystickDriver.app"))
        .find(|app| app.exists());
    found.or_else(|| {
        let asked = Command::new("/usr/bin/mdfind")
            .arg(format!("kMDItemCFBundleIdentifier == '{BUNDLE}'"))
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&asked.stdout);
        text.lines().next().map(PathBuf::from)
    })
}

fn program(app: &Path) -> PathBuf {
    app.join("Contents/MacOS/OpenJoystickDriver")
}

#[derive(Default)]
pub struct OjdPads {
    app: Option<PathBuf>,
}

/// Set when a virtual controller could not be created because the app was closed.
static CLOSED: AtomicBool = AtomicBool::new(false);

impl PadFactory for OjdPads {
    fn connect(&mut self) -> Result<(), Problem> {
        let app = self
            .app
            .take()
            .filter(|app| app.exists())
            .or_else(find)
            .ok_or(Problem::NoOjd)?;
        if CLOSED.swap(false, Ordering::SeqCst) {
            // In the background, without a window.
            let _ = Command::new("/usr/bin/open").arg("-gj").arg(&app).status();
        }
        self.app = Some(app);
        Ok(())
    }

    fn create(&mut self, kind: OutputKind) -> Result<Box<dyn VirtualPad>, Problem> {
        let app = self.app.as_ref().ok_or(Problem::NoOjd)?;
        let (profile, model) = profile(kind);
        let failed = |e: std::io::Error| Problem::VirtualPadFailed(e.to_string());
        let (ours, theirs) = UnixStream::pair().map_err(failed)?;
        // The engine must never wait for it.
        ours.set_nonblocking(true).map_err(failed)?;
        let child = Command::new(program(app))
            // Under this name the app is a command.
            .arg0("ojd")
            .args(["--timeout", "4", "virtual", "feed", "--as", profile])
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        OURS.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .awaited
            .push(model);
        Ok(Box::new(OjdPad {
            input: ours,
            waiting: Vec::new(),
            state: watch(child),
            model,
        }))
    }

    fn disconnect(&mut self) {
        self.app = None;
    }
}

#[derive(Default)]
struct State {
    /// It takes about two seconds until games can see it.
    ready: AtomicBool,
    problem: Mutex<Option<Problem>>,
    /// Large and small motor, and until when.
    motors: Mutex<(u8, u8, Option<Instant>)>,
}

struct OjdPad {
    input: UnixStream,
    /// The rest of a line that did not fit.
    waiting: Vec<u8>,
    state: Arc<State>,
    model: (u16, u16),
}

impl VirtualPad for OjdPad {
    fn submit(&mut self, report: &PadReport) -> Result<bool, Problem> {
        let problem = self.state.problem.lock();
        if let Some(problem) = &*problem.unwrap_or_else(PoisonError::into_inner) {
            return Err(problem.clone());
        }
        self.flush()?;
        if !self.state.ready.load(Ordering::SeqCst) || self.waiting.len() > BACKLOG {
            return Ok(false);
        }
        self.waiting.extend_from_slice(line(report).as_bytes());
        self.flush()?;
        Ok(true)
    }

    fn feedback(&mut self) -> Feedback {
        let motors = self.state.motors.lock();
        let (large_motor, small_motor, until) = *motors.unwrap_or_else(PoisonError::into_inner);
        if until.is_some_and(|until| Instant::now() >= until) {
            return Feedback::default();
        }
        Feedback {
            large_motor,
            small_motor,
            slot: None, // macOS has no player numbers
        }
    }
}

impl OjdPad {
    fn flush(&mut self) -> Result<(), Problem> {
        while !self.waiting.is_empty() {
            match self.input.write(&self.waiting) {
                Ok(n) => {
                    self.waiting.drain(..n);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(Problem::VirtualPadFailed(e.to_string())),
            }
        }
        Ok(())
    }
}

/// It ends together with its input, which closes right after this.
impl Drop for OjdPad {
    fn drop(&mut self) {
        let mut ours = OURS.lock().unwrap_or_else(PoisonError::into_inner);
        // It may never have been seen, and then the next of its kind must not be taken for it.
        if !self.state.ready.load(Ordering::SeqCst)
            && let Some(i) = ours.awaited.iter().position(|m| *m == self.model)
        {
            ours.awaited.remove(i);
        }
    }
}

/// Sticks run from -1 to 1 with down positive, triggers from 0 to 1.
fn line(r: &PadReport) -> String {
    const BUTTONS: [(u16, &str); 11] = [
        (button::A, "South"),
        (button::B, "East"),
        (button::X, "West"),
        (button::Y, "North"),
        (button::BACK, "Back"),
        (button::START, "Start"),
        (button::GUIDE, "Guide"),
        (button::LEFT_STICK, "LeftStickClick"),
        (button::RIGHT_STICK, "RightStickClick"),
        (button::LEFT_SHOULDER, "LeftShoulder"),
        (button::RIGHT_SHOULDER, "RightShoulder"),
    ];
    const DPAD: [(u16, &str); 4] = [
        (button::UP, "DpadUp"),
        (button::DOWN, "DpadDown"),
        (button::LEFT, "DpadLeft"),
        (button::RIGHT, "DpadRight"),
    ];
    let names = |all: &[(u16, &'static str)]| -> Vec<&'static str> {
        all.iter()
            .filter(|(bit, _)| r.buttons & bit != 0)
            .map(|(_, name)| *name)
            .collect()
    };
    let stick = |v: i16| rounded((f64::from(v) / 32767.0).max(-1.0));
    let trigger = |v: u8| rounded(f64::from(v) / 255.0);
    json!({
        "buttons": names(&BUTTONS),
        "dpad": names(&DPAD),
        "axes": {
            "LeftStickX": stick(r.left_x),
            "LeftStickY": stick(-r.left_y.max(-i16::MAX)),
            "RightStickX": stick(r.right_x),
            "RightStickY": stick(-r.right_y.max(-i16::MAX)),
            "LeftTrigger": trigger(r.left_trigger),
            "RightTrigger": trigger(r.right_trigger),
        },
    })
    .to_string()
        + "\n"
}

fn rounded(v: f64) -> f64 {
    (v * 100_000.0).round() / 100_000.0
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MotorCommand {
    r#type: String,
    #[serde(default)]
    intensities: Intensities,
    duration_milliseconds: Option<u64>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Intensities {
    low_frequency: u32,
    high_frequency: u32,
}

/// What a game asks of the motors: large, small, and for how long if it says so.
fn motors(line: &str) -> Option<(u8, u8, Option<Duration>)> {
    let command: MotorCommand = serde_json::from_str(line).ok()?;
    let strength = |v: u32| u8::try_from(v / 257).unwrap_or(u8::MAX);
    match command.r#type.as_str() {
        "SetRumble" => Some((
            strength(command.intensities.low_frequency),
            strength(command.intensities.high_frequency),
            command.duration_milliseconds.map(Duration::from_millis),
        )),
        "StopRumble" => Some((0, 0, None)),
        _ => None,
    }
}

/// Follows what the command says until it ends.
fn watch(mut child: Child) -> Arc<State> {
    let state = Arc::new(State::default());
    if let Some(output) = child.stdout.take() {
        let state = state.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some((large, small, time)) = motors(&line) {
                    let until = time.map(|t| Instant::now() + t);
                    *state.motors.lock().unwrap_or_else(PoisonError::into_inner) =
                        (large, small, until);
                }
            }
        });
    }
    let watched = state.clone();
    std::thread::spawn(move || {
        let mut last = String::new();
        if let Some(messages) = child.stderr.take() {
            for line in BufReader::new(messages).lines().map_while(Result::ok) {
                if line.starts_with("Publishing") {
                    watched.ready.store(true, Ordering::SeqCst);
                }
                last = line;
            }
        }
        let code = child.wait().ok().and_then(|s| s.code());
        let problem = match code {
            Some(NOT_RUNNING) => {
                CLOSED.store(true, Ordering::SeqCst);
                Problem::OjdNotRunning
            }
            Some(USAGE) => Problem::OldOjd,
            _ => Problem::VirtualPadFailed(last),
        };
        *watched
            .problem
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(problem);
    });
    state
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_becomes_one_line() {
        let r = PadReport {
            buttons: button::A | button::LEFT_STICK | button::UP,
            left_x: i16::MIN,
            left_y: i16::MAX,
            right_y: i16::MIN,
            right_trigger: 255,
            ..Default::default()
        };
        let text = line(&r);
        assert!(text.ends_with("}\n") && text.matches('\n').count() == 1);
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["buttons"], json!(["South", "LeftStickClick"]));
        assert_eq!(v["dpad"], json!(["DpadUp"]));
        // Up is negative there.
        assert_eq!(v["axes"]["LeftStickX"], json!(-1.0));
        assert_eq!(v["axes"]["LeftStickY"], json!(-1.0));
        assert_eq!(v["axes"]["RightStickY"], json!(1.0));
        assert_eq!(v["axes"]["RightTrigger"], json!(1.0));
    }

    #[test]
    fn games_reach_the_motors() {
        let set = r#"{"apiVersion":"openjoystickdriver/v1alpha7","durationMilliseconds":2550,"intensities":{"highFrequency":29491,"leftHaptic":0,"leftTrigger":0,"lowFrequency":65535},"kind":"RumbleCommand","type":"SetRumble"}"#;
        assert_eq!(
            motors(set),
            Some((255, 114, Some(Duration::from_millis(2550))))
        );
        assert_eq!(
            motors(r#"{"kind":"RumbleCommand","type":"StopRumble"}"#),
            Some((0, 0, None))
        );
        assert_eq!(motors(r#"{"type":"SetLight"}"#), None);
        assert_eq!(motors("nonsense"), None);
    }
}
