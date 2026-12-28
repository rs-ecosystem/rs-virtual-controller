//! The whole way on a real Mac: a gamepad, the engine, `OpenJoystickDriver`, and what comes out.
//! Needs that app to run, and creates virtual gamepads for a moment, so it only runs when asked:
//! `cargo test -p shared --test macos -- --ignored --nocapture`
#![cfg(target_os = "macos")]

use std::io::Write;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use shared::domain::output::OutputKind;
use shared::domain::report::button;
use shared::engine::{ControllerOp, ControllerSnapshot, Engine, EngineOp, Snapshot, Status};

/// Stands in for a real gamepad. To the engine it is one that belongs to somebody else.
struct Original(Child);

impl Original {
    fn connect(profile: &str) -> Self {
        let app = "/Applications/OpenJoystickDriver.app/Contents/MacOS/OpenJoystickDriver";
        let child = Command::new(app)
            .arg0("ojd")
            .args(["--timeout", "4", "virtual", "feed", "--as", profile])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("OpenJoystickDriver");
        Self(child)
    }
    fn send(&mut self, line: &str) {
        writeln!(self.0.stdin.as_mut().unwrap(), "{line}").unwrap();
    }
}
impl Drop for Original {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

fn until(what: &str, engine: &Engine, condition: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let deadline = Instant::now() + Duration::from_secs(9);
    loop {
        let s = engine.snapshot();
        if condition(&s) {
            return s;
        }
        assert!(Instant::now() < deadline, "timed out: {what}: {s:#?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn only(s: &Snapshot) -> &ControllerSnapshot {
    assert_eq!(s.controllers.len(), 1, "{:#?}", s.controllers);
    &s.controllers[0]
}

fn whole_way(profile: &str, output: OutputKind) {
    let folder = tempfile::tempdir().unwrap();
    let mut original = Original::connect(profile);
    let engine = Engine::for_this_pc(folder.path());
    let s = until("it is listed", &engine, |s| {
        s.controllers.iter().any(|c| c.status == Status::Off)
    });
    let key = only(&s).key.clone();
    println!("{profile}: {} | {key}", only(&s).name);
    engine.execute(EngineOp::Controller(
        key.clone(),
        ControllerOp::SetOutput(output),
    ));
    engine.execute(EngineOp::Controller(
        key.clone(),
        ControllerOp::Activate(true),
    ));
    let started = Instant::now();
    until("games get the virtual one instead", &engine, |s| {
        s.controllers.iter().any(|c| c.hidden)
    });
    println!("  taken over after {:?}", started.elapsed());

    // It is still read, and what this app created is not listed.
    original.send(r#"{"buttons":["South"],"axes":{"LeftStickX":1}}"#);
    let s = until("input", &engine, |s| {
        s.controllers
            .iter()
            .any(|c| c.report.buttons == button::A && c.report.left_x > 32000)
    });
    assert_eq!(only(&s).status, Status::Converting);
    if std::env::var_os("RS_HOLD").is_some() {
        for i in 0..400 {
            let (x, a) = (f64::from(i % 40) / 40.0, i % 20 < 10);
            let b = if a { r#""South""# } else { "" };
            original.send(&format!(
                r#"{{"buttons":[{b}],"axes":{{"LeftStickX":{x}}}}}"#
            ));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    original.send("{}");
    until("release", &engine, |s| only(s).report.buttons == 0);

    // Off again, everything is as it was.
    engine.execute(EngineOp::Controller(
        key.clone(),
        ControllerOp::Activate(false),
    ));
    until("shared again", &engine, |s| {
        let c = only(s);
        !c.hidden && c.status == Status::Off
    });

    // The next connection has another number, and it is still the same gamepad.
    drop(original);
    until("gone", &engine, |s| s.controllers.is_empty());
}

#[test]
#[ignore = "needs OpenJoystickDriver"]
fn a_playstation_controller_becomes_an_xbox_one() {
    whole_way("in-control-compatible", OutputKind::Xbox);
}

#[test]
#[ignore = "needs OpenJoystickDriver"]
fn a_controller_can_become_one_of_its_own_model() {
    whole_way("in-control-compatible", OutputKind::PlayStation);
}

#[test]
#[ignore = "needs OpenJoystickDriver"]
fn a_gamepad_that_sdl_reads_without_naming_it_works_too() {
    whole_way("generic", OutputKind::Xbox);
}
