//! Runs the real input pipeline against simulated controllers; only the Xbox driver is faked.
#![cfg(debug_assertions)]

use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use shared::domain::report::{XboxReport, button};
use shared::engine::demo::SimulatedPad;
use shared::engine::hider::{DeviceHider, HidHideSession};
use shared::engine::pads::{Feedback, PadFactory, VirtualPad};
use shared::engine::store::SettingsStore;
use shared::engine::{
    ControllerOp, ControllerSnapshot, Engine, EngineOp, LayoutSource, Side, Snapshot, Status,
    StickChange,
};

#[derive(Default)]
struct Bus {
    broken: AtomicBool,
    missing: AtomicBool,
    disconnected: AtomicBool,
    /// What the game asks the motors to do.
    rumble: Mutex<(u8, u8)>,
    /// Last report and whether it is still plugged in, per pad created.
    pads: Mutex<Vec<(XboxReport, bool)>>,
}
#[derive(Clone)]
struct FakePads(Arc<Bus>);
struct FakePad(Arc<Bus>, usize);

impl PadFactory for FakePads {
    fn connect(&mut self) -> Result<(), String> {
        if self.0.missing.load(SeqCst) {
            Err("missing".into())
        } else {
            Ok(())
        }
    }
    fn create(&mut self) -> Result<Box<dyn VirtualPad>, String> {
        let mut pads = self.0.pads.lock().unwrap();
        pads.push((XboxReport::default(), true));
        Ok(Box::new(FakePad(self.0.clone(), pads.len() - 1)))
    }
    fn disconnect(&mut self) {
        self.0.disconnected.store(true, SeqCst);
    }
}
impl VirtualPad for FakePad {
    fn submit(&mut self, r: &XboxReport) -> Result<bool, String> {
        if self.0.broken.load(SeqCst) {
            return Err("broken".into());
        }
        self.0.pads.lock().unwrap()[self.1].0 = *r;
        Ok(true)
    }
    fn feedback(&mut self) -> Feedback {
        let (large_motor, small_motor) = *self.0.rumble.lock().unwrap();
        Feedback {
            large_motor,
            small_motor,
            slot: None,
        }
    }
}
impl Drop for FakePad {
    fn drop(&mut self) {
        self.0.pads.lock().unwrap()[self.1].1 = false;
    }
}

struct Fixture {
    engine: Option<Engine>,
    bus: Arc<Bus>,
    dir: tempfile::TempDir,
    /// SDL is one per process, so these tests take turns.
    _turn: MutexGuard<'static, ()>,
}

impl Fixture {
    fn new() -> Self {
        static TURN: Mutex<()> = Mutex::new(());
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let mut f = Self {
            engine: None,
            bus: Arc::default(),
            dir: tempfile::tempdir().unwrap(),
            _turn: turn,
        };
        f.start(None);
        f
    }
    fn start(&mut self, hider: Option<DeviceHider>) {
        self.engine = None;
        let pads = Box::new(FakePads(self.bus.clone()));
        self.engine = Some(Engine::start(
            pads,
            hider,
            SettingsStore::new(self.dir.path()),
            Duration::from_millis(700),
        ));
        self.run(EngineOp::CancelChanges); // returns once the engine is running
    }
    fn run(&self, op: EngineOp) -> Snapshot {
        self.engine.as_ref().unwrap().execute(op)
    }
    fn state(&self) -> Snapshot {
        self.run(EngineOp::Poll)
    }
    fn current(&self) -> Option<ControllerSnapshot> {
        self.state()
            .controllers
            .into_iter()
            .find(|c| c.vendor_id == 0x7E57)
    }
    fn op(&self, op: ControllerOp) -> ControllerSnapshot {
        let key = self.current().expect("a controller").key;
        self.run(EngineOp::Controller(key, op));
        self.current().expect("a controller")
    }
    fn until(&self, what: &str, condition: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !condition(self) {
            assert!(
                Instant::now() < deadline,
                "timed out: {what}; {:?}; {:?}",
                self.state(),
                self.bus.pads.lock().unwrap()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn until_status(&self, status: Status) {
        self.until(&format!("{status:?}"), |f| {
            f.current().is_some_and(|c| c.status == status)
        });
    }
    fn pad(&self, i: usize) -> (XboxReport, bool) {
        self.bus.pads.lock().unwrap()[i]
    }
    fn count(&self) -> usize {
        self.bus.pads.lock().unwrap().len()
    }
    fn expect(&self, pad: &SimulatedPad, b: i32, gives: u16) {
        pad.button(b, true);
        self.until(&format!("button {b} gives {gives:#x}"), |f| {
            f.pad(f.count() - 1).0.buttons == gives
        });
        pad.button(b, false);
        self.until("release", |f| f.pad(f.count() - 1).0.buttons == 0);
    }
    fn saved(&self) -> shared::domain::settings::AppSettings {
        SettingsStore::new(self.dir.path()).load()
    }
}

fn sim(product: u16, buttons: u16) -> SimulatedPad {
    SimulatedPad::attach("Simulated Pad", product, 4, buttons, false).unwrap()
}
fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

#[test]
fn unknown_pad_is_converted_automatically() {
    let f = Fixture::new();
    let pad = sim(1, 15);
    f.until_status(Status::Converting);
    assert_eq!(
        (f.current().unwrap().layout, f.count()),
        (LayoutSource::Guessed, 1)
    );
    pad.button(0, true);
    pad.hat(1);
    pad.axis(1, -32768);
    pad.axis(2, 32767);
    pad.button(9, true);
    let expected = XboxReport {
        buttons: button::A | button::UP,
        right_trigger: 255,
        left_y: 32767,
        right_x: 32767,
        ..Default::default()
    };
    f.until("report", |f| f.pad(0).0 == expected);
    for b in [0, 9] {
        pad.button(b, false);
    }
    pad.hat(0);
    pad.axis(1, 0);
    pad.axis(2, 0);
    f.until("release", |f| f.pad(0).0 == XboxReport::default());
}

#[test]
fn dropout_keeps_the_virtual_pad_and_reconnects_to_it() {
    let f = Fixture::new();
    let pad = sim(2, 12);
    f.until_status(Status::Converting);
    pad.button(1, true);
    f.until("press", |f| f.pad(0).0.buttons == button::A);
    drop(pad);
    f.until("removal", |f| f.current().is_none());
    assert_eq!(f.pad(0), (XboxReport::default(), true));
    let again = sim(2, 12);
    f.until_status(Status::Converting);
    assert_eq!(
        (f.count(), f.current().unwrap().layout),
        (1, LayoutSource::Guessed)
    );
    drop(again);
    f.until("unplugged after the grace period", |f| !f.pad(0).1);
}

#[test]
fn switching_one_controller_off_unplugs_and_is_remembered() {
    let f = Fixture::new();
    let _pad = sim(3, 12);
    f.until_status(Status::Converting);
    assert_eq!(f.op(ControllerOp::SetEnabled(false)).status, Status::Off);
    assert!(!f.pad(0).1);
    assert_eq!(
        f.saved().controllers.values().next().unwrap().enabled,
        Some(false)
    );
    f.op(ControllerOp::SetEnabled(true));
    f.until_status(Status::Converting);
}

#[test]
fn main_switch_releases_everything_and_is_remembered() {
    let mut f = Fixture::new();
    let pad = sim(4, 12);
    f.until_status(Status::Converting);
    f.op(ControllerOp::StartWizard);
    f.bus.disconnected.store(false, SeqCst);
    let off = f.run(EngineOp::SetActive(false));
    assert!(
        !off.active
            && off.controllers[0].status == Status::Paused
            && off.controllers[0].wizard.is_none()
    );
    assert!(!f.pad(0).1 && f.bus.disconnected.load(SeqCst));
    pad.button(1, true);
    pause(500); // longer than the settle time, so a leak would have created a pad
    assert_eq!(f.count(), 1);
    drop(pad);
    f.start(None);
    assert!(!f.state().active && !f.saved().active);
}

#[test]
fn main_switch_can_be_turned_back_on() {
    let f = Fixture::new();
    let pad = sim(5, 12);
    for i in 0..3 {
        f.until_status(Status::Converting);
        assert_eq!(f.count(), i + 1);
        f.expect(&pad, 1, button::A);
        f.run(EngineOp::SetActive(false));
        assert!(!f.pad(i).1);
        f.run(EngineOp::SetActive(true));
    }
    f.until_status(Status::Converting);
    assert_eq!(f.current().unwrap().layout, LayoutSource::Guessed);
}

#[test]
fn switching_off_removes_a_pad_kept_for_a_dropout() {
    let f = Fixture::new();
    let pad = sim(6, 12);
    f.until_status(Status::Converting);
    drop(pad);
    f.until("removal", |f| f.current().is_none());
    assert!(f.pad(0).1);
    f.run(EngineOp::SetActive(false));
    assert!(!f.pad(0).1);
}

#[derive(Default)]
struct Hidden {
    list: Vec<String>,
    active: bool,
    busy: bool,
}
struct Session(Arc<Mutex<Hidden>>);
impl HidHideSession for Session {
    fn applications_inverted(&self) -> Result<bool, String> {
        Ok(false)
    }
    fn active(&self) -> Result<bool, String> {
        Ok(self.0.lock().unwrap().active)
    }
    fn set_active(&mut self, on: bool) -> Result<(), String> {
        self.0.lock().unwrap().active = on;
        Ok(())
    }
    fn applications(&self) -> Result<Vec<String>, String> {
        Ok(vec!["app".into()])
    }
    fn set_applications(&mut self, _: &[String]) -> Result<(), String> {
        Ok(())
    }
    fn hidden(&self) -> Result<Vec<String>, String> {
        Ok(self.0.lock().unwrap().list.clone())
    }
    fn set_hidden(&mut self, list: &[String]) -> Result<(), String> {
        self.0.lock().unwrap().list = list.to_vec();
        Ok(())
    }
}

#[test]
fn switching_off_keeps_trying_until_originals_are_visible_again() {
    let mut f = Fixture::new();
    let driver = Arc::new(Mutex::new(Hidden {
        list: vec!["PAD".into()],
        active: true,
        busy: true,
    }));
    let state = f.dir.path().join("hidden-devices.json");
    std::fs::write(&state, r#"{"Hidden":["PAD"],"Activated":true}"#).unwrap();
    let d = driver.clone();
    let open = Box::new(move || -> Result<Option<Box<dyn HidHideSession>>, String> {
        if d.lock().unwrap().busy {
            Err("busy".into())
        } else {
            Ok(Some(Box::new(Session(d.clone()))))
        }
    });
    f.start(Some(DeviceHider::new(
        open,
        state,
        Some("app".into()),
        Box::new(|_| {}),
    )));
    f.run(EngineOp::SetActive(false));
    f.until("problem shown", |f| {
        f.state().hide_problem.as_deref() == Some("busy")
    });
    driver.lock().unwrap().busy = false;
    f.until("restored", |_| {
        let d = driver.lock().unwrap();
        d.list.is_empty() && !d.active
    });
    f.until("problem cleared", |f| f.state().hide_problem.is_none());
}

#[test]
fn wizard_records_a_layout_that_takes_effect_and_persists() {
    let f = Fixture::new();
    let pad = sim(7, 12);
    f.until_status(Status::Converting);
    assert_eq!(f.op(ControllerOp::StartWizard).wizard.unwrap().index, 0);
    pad.button(7, true);
    pause(60);
    assert_eq!(f.pad(0).0, XboxReport::default()); // games must not react while recording
    pad.button(7, false);
    f.until("step 2", |f| {
        f.current().unwrap().wizard.is_some_and(|w| w.index == 1)
    });
    let mut now = f.current().unwrap();
    while now.wizard.is_some() {
        now = f.op(ControllerOp::SkipWizardStep);
    }
    assert_eq!(now.layout, LayoutSource::Custom);
    f.expect(&pad, 7, button::A);
    assert!(
        f.saved()
            .controllers
            .values()
            .next()
            .unwrap()
            .mapping
            .as_ref()
            .unwrap()
            .contains("a:b7")
    );
    assert_eq!(
        f.op(ControllerOp::ResetLayout).layout,
        LayoutSource::Guessed
    );
    f.expect(&pad, 1, button::A);
}

#[test]
fn single_button_change_swaps_persists_and_resets() {
    let mut f = Fixture::new();
    let pad = sim(8, 12); // classic order: b1 is A, b2 is B
    f.until_status(Status::Converting);
    assert_eq!(
        f.op(ControllerOp::StartChange("a".into()))
            .waiting_for
            .as_deref(),
        Some("a")
    );
    pad.button(2, true);
    pause(60);
    assert_eq!(f.pad(0).0, XboxReport::default()); // nor see the press that picks the control
    pad.button(2, false);
    f.until("changed", |f| f.current().unwrap().changes.len() == 2);
    let now = f.current().unwrap();
    assert_eq!(
        (now.waiting_for, now.change_message.as_deref()),
        (None, Some("A dan B ditukar."))
    );
    f.expect(&pad, 2, button::A);
    f.expect(&pad, 1, button::B);

    drop(pad);
    f.start(None);
    let pad = sim(8, 12);
    f.until_status(Status::Converting);
    f.expect(&pad, 2, button::A);
    assert!(
        f.op(ControllerOp::ResetButton("a".into()))
            .changes
            .is_empty()
    );
    f.expect(&pad, 1, button::A);
    f.expect(&pad, 2, button::B);
}

#[test]
fn moving_a_stick_does_not_change_a_button() {
    let f = Fixture::new();
    let pad = sim(9, 12);
    f.until_status(Status::Converting);
    f.op(ControllerOp::StartChange("a".into()));
    pad.axis(0, 32767);
    pause(60);
    pad.axis(0, 0);
    f.until("message", |f| f.current().unwrap().change_message.is_some());
    let now = f.current().unwrap();
    assert!(now.waiting_for.is_some() && now.changes.is_empty());
    f.run(EngineOp::CancelChanges);
    assert!(f.current().unwrap().waiting_for.is_none());
    f.expect(&pad, 1, button::A);
}

#[test]
fn stick_settings_reach_the_game_and_reset_together() {
    let f = Fixture::new();
    let pad = sim(10, 12);
    f.until_status(Status::Converting);
    f.op(ControllerOp::SetStick(
        Side::Right,
        StickChange::InvertY(true),
    ));
    pad.axis(3, 32767);
    pad.axis(1, 32767);
    f.until("only the right stick inverted", |f| {
        (f.pad(0).0.right_y, f.pad(0).0.left_y) == (32767, -32767)
    });
    assert!(
        f.saved()
            .controllers
            .values()
            .next()
            .unwrap()
            .right_stick
            .invert_y
    );
    f.op(ControllerOp::ResetCustomizing);
    f.until("reset", |f| {
        (f.pad(0).0.right_y, f.pad(0).0.left_y) == (-32767, -32767)
    });
}

#[test]
fn recovers_when_the_driver_appears_later_or_breaks() {
    let f = Fixture::new();
    f.bus.missing.store(true, SeqCst);
    let pad = sim(11, 12);
    f.until_status(Status::WaitingForDriver);
    assert_eq!(f.state().driver_problem.as_deref(), Some("missing"));
    f.bus.missing.store(false, SeqCst);
    f.until_status(Status::Converting);
    f.bus.broken.store(true, SeqCst);
    pad.button(1, true);
    f.until("failure noticed", |f| {
        f.state().driver_problem.as_deref() == Some("broken")
    });
    assert!(!f.pad(0).1);
    f.bus.broken.store(false, SeqCst);
    f.until("recovered", |f| {
        f.count() > 1 && f.pad(f.count() - 1).0.buttons == button::A
    });
}

#[test]
fn wheels_are_left_alone_until_switched_on() {
    let f = Fixture::new();
    let _wheel = SimulatedPad::attach("Wheel", 12, 4, 12, true).unwrap();
    f.until_status(Status::Off);
    assert_eq!(f.count(), 0);
    f.op(ControllerOp::SetEnabled(true));
    f.until_status(Status::Converting);
}

#[test]
fn vibration_reaches_the_controller_until_it_is_switched_off() {
    let mut f = Fixture::new();
    let pad = sim(13, 12);
    f.until_status(Status::Converting);
    assert!(f.current().unwrap().vibration);
    *f.bus.rumble.lock().unwrap() = (255, 128);
    f.until("vibrating", |_| pad.motors() == (65535, 128 * 257));

    f.op(ControllerOp::SetVibration(false));
    f.until("stopped at once", |_| pad.motors() == (0, 0));
    *f.bus.rumble.lock().unwrap() = (200, 200);
    pause(1300); // past the refresh that keeps a long vibration going
    assert_eq!(pad.motors(), (0, 0));
    f.expect(&pad, 1, button::A); // everything else still works

    drop(pad);
    f.start(None);
    let pad = sim(13, 12);
    f.until_status(Status::Converting);
    pause(100);
    assert!(!f.current().unwrap().vibration && pad.motors() == (0, 0));

    f.op(ControllerOp::SetVibration(true));
    f.until("vibrating again", |_| {
        pad.motors() == (200 * 257, 200 * 257)
    });
    *f.bus.rumble.lock().unwrap() = (0, 0);
    f.until("the game stops it", |_| pad.motors() == (0, 0));
}
