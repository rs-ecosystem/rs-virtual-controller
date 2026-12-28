//! Runs the real input pipeline against simulated controllers; only the Xbox driver is faked.
#![cfg(debug_assertions)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use shared::domain::calibration::{Measure, Outcome};
use shared::domain::mapping::Note;
use shared::domain::output::OutputKind;
use shared::domain::problem::Problem;
use shared::domain::report::{PadReport, button};
use shared::engine::demo::SimulatedPad;
use shared::engine::hider::{DeviceHider, HidHideSession};
use shared::engine::identity::{DeviceInfo, Identify, Identity};
use shared::engine::pads::{Feedback, PadFactory, VirtualPad};
use shared::engine::replug::{Hold, Replug};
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
    pads: Mutex<Vec<(PadReport, bool)>>,
    kinds: Mutex<Vec<OutputKind>>,
    /// How simulated controllers are identified, by product number. Others are ordinary.
    identities: Mutex<BTreeMap<u16, Identity>>,
    /// Player slots of the real controllers, by product number, and of every virtual one ever made.
    real_slots: Mutex<BTreeMap<u16, u8>>,
    virtual_slots: Mutex<Vec<Option<u8>>>,
    /// The helper service: whether it is installed, and what it was asked to do.
    helper: AtomicBool,
    replugs: Mutex<Vec<(Vec<String>, Hold)>>,
    /// `HidHide` started after the app, so it hides controllers from the app as well.
    stranger: AtomicBool,
}
impl Bus {
    /// Like Windows: the lowest number nobody holds.
    fn next_slot(&self) -> u8 {
        let pads = self.pads.lock().unwrap();
        let mut taken: Vec<u8> = self.real_slots.lock().unwrap().values().copied().collect();
        let virtuals = self.virtual_slots.lock().unwrap();
        taken.extend(
            virtuals
                .iter()
                .zip(&*pads)
                .filter(|(_, p)| p.1)
                .filter_map(|(s, _)| *s),
        );
        (0..).find(|s| !taken.contains(s)).unwrap()
    }
}

#[derive(Clone)]
struct FakePads(Arc<Bus>);
struct FakePad(Arc<Bus>, usize);

impl PadFactory for FakePads {
    fn connect(&mut self) -> Result<(), Problem> {
        if self.0.missing.load(SeqCst) {
            Err("missing".into())
        } else {
            Ok(())
        }
    }
    fn create(&mut self, kind: OutputKind) -> Result<Box<dyn VirtualPad>, Problem> {
        self.0.kinds.lock().unwrap().push(kind);
        let slot = (kind == OutputKind::Xbox).then(|| self.0.next_slot());
        self.0.virtual_slots.lock().unwrap().push(slot);
        let mut pads = self.0.pads.lock().unwrap();
        pads.push((PadReport::default(), true));
        Ok(Box::new(FakePad(self.0.clone(), pads.len() - 1)))
    }
    fn disconnect(&mut self) {
        self.0.disconnected.store(true, SeqCst);
    }
}
impl VirtualPad for FakePad {
    fn submit(&mut self, r: &PadReport) -> Result<bool, Problem> {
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
            slot: self.0.virtual_slots.lock().unwrap()[self.1],
        }
    }
}
impl Identify for FakePads {
    fn is_denied(&self, _id: &str) -> bool {
        self.0.stranger.load(SeqCst)
    }
    fn slot(&self, device: &DeviceInfo) -> Option<u8> {
        self.0
            .real_slots
            .lock()
            .unwrap()
            .get(&device.product_id)
            .copied()
    }
    fn identify(&self, device: &DeviceInfo) -> Identity {
        // A real controller connected to this computer must not join in.
        if device.vendor_id != 0x7E57 {
            return Identity::Virtual;
        }
        let known = self.0.identities.lock().unwrap();
        known
            .get(&device.product_id)
            .cloned()
            .unwrap_or(Identity::Ordinary {
                hide: vec![format!("PAD-{}", device.product_id)],
            })
    }
}
impl Replug for FakePads {
    fn is_ready(&self) -> bool {
        self.0.helper.load(SeqCst)
    }
    fn replug(&self, ids: &[String], hold: Hold) {
        self.0.replugs.lock().unwrap().push((ids.to_vec(), hold));
    }
}
impl Drop for FakePad {
    fn drop(&mut self) {
        // A failing test may have left the lock poisoned; panicking here would hide the reason.
        let mut pads = self.0.pads.lock().unwrap_or_else(PoisonError::into_inner);
        pads[self.1].1 = false;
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
            Box::new(FakePads(self.bus.clone())),
            Box::new(FakePads(self.bus.clone())),
            SettingsStore::new(self.dir.path()),
            Duration::from_millis(1500),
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
    /// Asks for a virtual controller and does not wait for it.
    fn ask(&self) {
        self.until("a gamepad", |f| f.current().is_some_and(|c| c.convertible));
        self.op(ControllerOp::Activate(true));
    }
    fn activate(&self) {
        self.ask();
        self.until_status(Status::Converting);
    }
    fn pad(&self, i: usize) -> (PadReport, bool) {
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
fn a_gamepad_is_only_read_until_it_is_activated() {
    let f = Fixture::new();
    let pad = sim(1, 15);
    f.until_status(Status::Off);
    pad.button(0, true);
    f.until("input is shown", |f| {
        f.current().unwrap().report.buttons == button::A
    });
    pad.button(0, false);
    assert!(f.count() == 0 && !f.current().unwrap().activated);
    f.activate();
    assert_eq!(
        (f.current().unwrap().layout, f.count()),
        (LayoutSource::Guessed, 1)
    );
    pad.button(0, true);
    pad.hat(1);
    pad.axis(1, -32768);
    pad.axis(2, 32767);
    pad.button(9, true);
    let expected = PadReport {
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
    f.until("release", |f| f.pad(0).0 == PadReport::default());
}

#[test]
fn dropout_keeps_the_virtual_pad_and_reconnects_to_it() {
    let f = Fixture::new();
    let pad = sim(2, 12);
    f.activate();
    pad.button(1, true);
    f.until("press", |f| f.pad(0).0.buttons == button::A);
    drop(pad);
    f.until("removal", |f| f.current().is_none());
    assert_eq!(f.pad(0), (PadReport::default(), true));
    let again = sim(2, 12);
    f.activate();
    assert_eq!(
        (f.count(), f.current().unwrap().layout),
        (1, LayoutSource::Guessed)
    );
    drop(again);
    f.until("unplugged after the grace period", |f| !f.pad(0).1);
}

#[test]
fn activation_belongs_to_one_gamepad_and_is_remembered() {
    let mut f = Fixture::new();
    let chosen = sim(3, 12);
    f.activate();
    let other = sim(103, 12);
    let states = |f: &Fixture| -> BTreeMap<u16, (Status, bool)> {
        let all = f.state().controllers;
        all.iter()
            .map(|c| (c.product_id, (c.status, c.activated)))
            .collect()
    };
    let expected = BTreeMap::from([(3, (Status::Converting, true)), (103, (Status::Off, false))]);
    f.until("only one is converted", |f| states(f) == expected);
    assert_eq!(f.count(), 1);

    drop((chosen, other));
    f.start(None);
    let _both = (sim(103, 12), sim(3, 12));
    f.until("the same after a restart", |f| states(f) == expected);

    let key = f
        .state()
        .controllers
        .iter()
        .find(|c| c.product_id == 3)
        .unwrap()
        .key
        .clone();
    f.run(EngineOp::Controller(key, ControllerOp::Activate(false)));
    assert!(!f.pad(f.count() - 1).1 && f.saved().activated.is_empty());
}

#[test]
fn main_switch_releases_everything_and_is_remembered() {
    let mut f = Fixture::new();
    let pad = sim(4, 12);
    f.activate();
    f.op(ControllerOp::Test(true));
    f.bus.disconnected.store(false, SeqCst);
    let off = f.run(EngineOp::SetActive(false));
    assert!(
        !off.active
            && off.controllers[0].status == Status::Paused
            && off.controllers[0].test.is_none()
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
        f.activate();
        assert_eq!(f.count(), i + 1);
        f.expect(&pad, 1, button::A);
        f.run(EngineOp::SetActive(false));
        assert!(!f.pad(i).1);
        f.run(EngineOp::SetActive(true));
    }
    f.activate();
    assert_eq!(f.current().unwrap().layout, LayoutSource::Guessed);
}

#[test]
fn switching_off_removes_a_pad_kept_for_a_dropout() {
    let f = Fixture::new();
    let pad = sim(6, 12);
    f.activate();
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
    fn applications_inverted(&self) -> Result<bool, Problem> {
        Ok(false)
    }
    fn active(&self) -> Result<bool, Problem> {
        Ok(self.0.lock().unwrap().active)
    }
    fn set_active(&mut self, on: bool) -> Result<(), Problem> {
        self.0.lock().unwrap().active = on;
        Ok(())
    }
    fn applications(&self) -> Result<Vec<String>, Problem> {
        Ok(vec!["app".into()])
    }
    fn set_applications(&mut self, _: &[String]) -> Result<(), Problem> {
        Ok(())
    }
    fn hidden(&self) -> Result<Vec<String>, Problem> {
        Ok(self.0.lock().unwrap().list.clone())
    }
    fn set_hidden(&mut self, list: &[String]) -> Result<(), Problem> {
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
    let open = Box::new(
        move || -> Result<Option<Box<dyn HidHideSession>>, Problem> {
            if d.lock().unwrap().busy {
                Err("busy".into())
            } else {
                Ok(Some(Box::new(Session(d.clone()))))
            }
        },
    );
    f.start(Some(DeviceHider::new(
        open,
        state,
        Some("app".into()),
        Box::new(|_| {}),
    )));
    f.run(EngineOp::SetActive(false));
    f.until("problem shown", |f| {
        f.state().hide_problem == Some("busy".into())
    });
    driver.lock().unwrap().busy = false;
    f.until("restored", |_| {
        let d = driver.lock().unwrap();
        d.list.is_empty() && !d.active
    });
    f.until("problem cleared", |f| f.state().hide_problem.is_none());
}

/// How many controls the player has changed.
fn changes(c: &ControllerSnapshot) -> usize {
    c.bindings
        .iter()
        .filter(|(k, v)| c.automatic[*k] != **v)
        .count()
}

#[test]
fn any_input_can_drive_any_control() {
    let mut f = Fixture::new();
    let pad = sim(7, 12);
    f.activate();
    // A stick direction by pushing it: the left stick now drives the right one.
    f.op(ControllerOp::StartChange("+rightx".into()));
    pad.axis(0, 32767);
    pause(60);
    pad.axis(0, 0);
    f.until("changed", |f| changes(&f.current().unwrap()) == 4); // both ways, on both sticks
    pad.axis(0, 32767);
    f.until("right stick", |f| {
        (f.pad(0).0.right_x, f.pad(0).0.left_x) == (32767, 0)
    });
    pad.axis(0, -32768);
    f.until("and back", |f| f.pad(0).0.right_x == -32767);
    pad.axis(0, 0);
    // From the list, without pressing: the D-pad moves a stick.
    f.op(ControllerOp::SetBinding("-lefty".into(), "h0.1".into()));
    pad.hat(1);
    f.until("up", |f| {
        f.pad(0).0.left_y == 32767 && f.pad(0).0.buttons == 0
    });
    pad.hat(0);
    f.until("centre", |f| f.pad(0).0.left_y == 0);
    f.op(ControllerOp::SetBinding("a".into(), String::new()));
    let kept = f.current().unwrap().bindings;
    assert_eq!(kept["a"], "");

    drop(pad);
    f.start(None);
    let pad = sim(7, 12);
    f.activate();
    assert_eq!(f.current().unwrap().bindings, kept);
    let plain = f.op(ControllerOp::ResetCustomizing);
    assert_eq!((changes(&plain), plain.layout), (0, LayoutSource::Guessed));
    f.expect(&pad, 1, button::A);
}

#[test]
fn a_layout_recorded_with_an_older_version_still_works_until_it_is_reset() {
    let mut f = Fixture::new();
    let pad = sim(47, 12);
    f.activate();
    let guid = f.saved().controllers.keys().next().cloned();
    f.op(ControllerOp::SetVibration(true)); // makes sure that this model has settings
    let guid = guid.unwrap_or_else(|| f.saved().controllers.keys().next().unwrap().clone());
    let mut settings = f.saved();
    settings.controllers.get_mut(&guid).unwrap().mapping =
        Some(format!("{guid},Simulated Pad,a:b7,"));
    drop(pad);
    f.engine = None;
    SettingsStore::new(f.dir.path()).save(&settings).unwrap();
    f.start(None);
    let pad = sim(47, 12);
    f.activate();
    assert_eq!(f.current().unwrap().layout, LayoutSource::Custom);
    f.expect(&pad, 7, button::A);
    f.op(ControllerOp::ResetCustomizing);
    assert_eq!(f.current().unwrap().layout, LayoutSource::Guessed);
    f.expect(&pad, 1, button::A);
}

#[test]
fn a_test_shows_everything_and_leaves_nothing_running() {
    let f = Fixture::new();
    let pad = SimulatedPad::attach_with("Modern Pad", 48, 4, 12, false, true).unwrap();
    f.until("read", |f| {
        f.current().is_some_and(|c| c.axes > 0 && c.facts.gyroscope)
    });
    let c = f.current().unwrap();
    assert!(c.facts.accelerometer && c.facts.rumble && c.facts.touchpads == [2]);
    assert!(c.test.is_none());
    f.op(ControllerOp::Test(true));
    let test = |f: &Fixture| f.current().and_then(|c| c.test);
    f.until("sensors on", |f| test(f).is_some_and(|t| t.sensors_on));
    pad.finger(1, Some((0.25, 0.75)));
    pad.button(5, true);
    pad.hat(4);
    let deadline = Instant::now() + Duration::from_millis(900);
    while Instant::now() < deadline {
        pad.motion([0.0, 1.0, 0.0], [0.0, 9.81, 0.0]);
        pause(8);
    }
    let t = test(&f).unwrap();
    assert_eq!(t.touches, [[(0.25, 0.75)]]);
    assert!(t.raw.buttons[5] && t.raw.hats == [4]);
    assert_eq!(t.gyroscope, Some([0.0, 1.0, 0.0]));
    let [pitch, yaw, roll] = t.orientation.unwrap();
    assert!((20.0..80.0).contains(&yaw) && pitch.abs() < 1.0 && roll.abs() < 1.0);
    let rate = t.rate.unwrap();
    assert!((40.0..200.0).contains(&rate), "{rate}");
    f.op(ControllerOp::Recentre);
    assert!(test(&f).unwrap().orientation.unwrap()[1].abs() < 5.0);

    f.op(ControllerOp::Vibrate(true));
    f.until("vibrates", |_| pad.motors().0 > 0);
    f.until("and stops", |_| pad.motors() == (0, 0));
    // A press made later in a game belongs to the game, so leaving the page ends the test.
    f.run(EngineOp::CancelChanges);
    assert!(test(&f).is_none());
    pause(100);
    assert!(test(&f).is_none());
}

#[test]
fn a_calibrated_stick_belongs_to_one_gamepad_and_its_mapping() {
    let mut f = Fixture::new();
    let pad = sim(49, 12);
    f.activate();
    f.op(ControllerOp::SetDeadzone(0.0));
    pad.axis(0, 4000); // it does not rest in the middle
    f.until("drift", |f| f.pad(0).0.left_x > 3000);
    f.op(ControllerOp::Test(true));
    let measure = |f: &Fixture, what| {
        f.op(ControllerOp::Measure(what));
        let ends = Instant::now() + Duration::from_secs(8);
        loop {
            let t = f.current().unwrap().test.unwrap();
            if let Some(done) = t.outcome {
                return done;
            }
            assert!(Instant::now() < ends);
            pause(10);
        }
    };
    assert_eq!(measure(&f, Measure::Rest), (Measure::Rest, Outcome::Done));
    f.until("still", |f| f.pad(0).0.left_x == 0);
    assert_eq!(
        measure(&f, Measure::Triggers),
        (Measure::Triggers, Outcome::PushFurther)
    );
    assert_eq!(f.saved().calibrations.len(), 1);

    drop(pad);
    f.start(None);
    let pad = sim(49, 12);
    f.activate();
    pad.axis(0, 4000);
    pause(200);
    assert_eq!(f.pad(f.count() - 1).0.left_x, 0);
    // Another input drives the stick now, so what was measured says nothing about it.
    f.op(ControllerOp::SetBinding("+leftx".into(), "+a3".into()));
    assert!(f.saved().calibrations.is_empty());
}

#[test]
fn single_button_change_swaps_persists_and_resets() {
    let mut f = Fixture::new();
    let pad = sim(8, 12); // classic order: b1 is A, b2 is B
    f.activate();
    assert_eq!(
        f.op(ControllerOp::StartChange("a".into()))
            .waiting_for
            .as_deref(),
        Some("a")
    );
    pad.button(2, true);
    pause(60);
    assert_eq!(f.pad(0).0, PadReport::default()); // nor see the press that picks the control
    pad.button(2, false);
    f.until("changed", |f| changes(&f.current().unwrap()) == 2);
    let now = f.current().unwrap();
    assert_eq!(
        (now.waiting_for, now.note),
        (
            None,
            Some(Note::Swapped {
                target: "a".into(),
                with: "b".into()
            })
        )
    );
    f.expect(&pad, 2, button::A);
    f.expect(&pad, 1, button::B);

    drop(pad);
    f.start(None);
    let pad = sim(8, 12);
    f.activate();
    f.expect(&pad, 2, button::A);
    let now = f.op(ControllerOp::ResetButton("a".into()));
    assert_eq!(changes(&now), 0);
    f.expect(&pad, 1, button::A);
    f.expect(&pad, 2, button::B);
}

#[test]
fn moving_a_stick_only_counts_for_a_button_when_the_layout_is_a_guess() {
    let f = Fixture::new();
    let pad = sim(9, 12);
    f.activate();
    let bump = |f: &Fixture| {
        f.op(ControllerOp::StartChange("a".into()));
        pad.axis(0, 32767);
        pause(60);
        pad.axis(0, 0);
        f.until("an answer", |f| f.current().unwrap().note.is_some());
        f.current().unwrap()
    };
    let now = bump(&f);
    assert!(now.waiting_for.is_none() && now.bindings["a"] == "+a0");
    f.op(ControllerOp::ResetCustomizing);
    f.expect(&pad, 1, button::A);
}

#[test]
fn stick_settings_reach_the_game_and_reset_together() {
    let f = Fixture::new();
    let pad = sim(10, 12);
    f.activate();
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
    f.ask();
    f.until_status(Status::WaitingForDriver);
    assert_eq!(f.state().driver_problem, Some("missing".into()));
    f.bus.missing.store(false, SeqCst);
    f.activate();
    f.bus.broken.store(true, SeqCst);
    pad.button(1, true);
    f.until("failure noticed", |f| {
        f.state().driver_problem == Some("broken".into())
    });
    assert!(!f.pad(0).1);
    f.bus.broken.store(false, SeqCst);
    f.until("recovered", |f| {
        f.count() > 1 && f.pad(f.count() - 1).0.buttons == button::A
    });
}

#[test]
fn vibration_reaches_the_controller_until_it_is_switched_off() {
    let mut f = Fixture::new();
    let pad = sim(13, 12);
    f.activate();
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
    f.activate();
    pause(100);
    assert!(!f.current().unwrap().vibration && pad.motors() == (0, 0));

    f.op(ControllerOp::SetVibration(true));
    f.until("vibrating again", |_| {
        pad.motors() == (200 * 257, 200 * 257)
    });
    *f.bus.rumble.lock().unwrap() = (0, 0);
    f.until("the game stops it", |_| pad.motors() == (0, 0));
}

impl Fixture {
    fn identify(&self, product: u16, identity: Identity) {
        self.bus
            .identities
            .lock()
            .unwrap()
            .insert(product, identity);
    }
}

#[test]
fn output_can_switch_to_playstation_while_playing_and_is_remembered() {
    let mut f = Fixture::new();
    let pad = sim(20, 12);
    f.activate();
    f.op(ControllerOp::StartChange("a".into()));
    pad.button(2, true);
    pause(60);
    pad.button(2, false);
    f.until("changed", |f| changes(&f.current().unwrap()) == 2);

    let now = f.op(ControllerOp::SetOutput(OutputKind::PlayStation));
    assert_eq!(now.output, OutputKind::PlayStation);
    f.until("the other kind", |f| f.count() == 2);
    assert!(!f.pad(0).1 && f.pad(1).1); // never both at once
    assert_eq!(
        *f.bus.kinds.lock().unwrap(),
        [OutputKind::Xbox, OutputKind::PlayStation]
    );
    f.expect(&pad, 2, button::A); // the change still applies

    drop(pad);
    f.start(None);
    let _pad = sim(20, 12);
    f.activate();
    assert_eq!(
        *f.bus.kinds.lock().unwrap().last().unwrap(),
        OutputKind::PlayStation
    );
}

#[test]
fn a_dropout_does_not_bring_back_the_old_kind() {
    let f = Fixture::new();
    let pad = sim(21, 12);
    f.activate();
    f.op(ControllerOp::SetOutput(OutputKind::PlayStation));
    f.until("the other kind", |f| f.count() == 2);
    drop(pad);
    f.until("removal", |f| f.current().is_none());
    let _again = sim(21, 12);
    f.activate();
    assert!(f.count() == 2 && f.pad(1).1 && !f.pad(0).1);
}

#[test]
fn every_part_of_an_xbox_controller_is_hidden_and_shown_again() {
    let mut f = Fixture::new();
    let driver = Arc::new(Mutex::new(Hidden::default()));
    let d = driver.clone();
    let open = Box::new(
        move || -> Result<Option<Box<dyn HidHideSession>>, Problem> {
            Ok(Some(Box::new(Session(d.clone()))))
        },
    );
    let state = f.dir.path().join("hidden-devices.json");
    f.start(Some(DeviceHider::new(
        open,
        state,
        Some("app".into()),
        Box::new(|_| {}),
    )));
    f.identify(
        23,
        Identity::XInput {
            hide: vec!["USB".into(), "HID".into()],
        },
    );
    let _pad = sim(23, 12);
    f.activate();
    f.until("both hidden", |f| f.current().unwrap().hidden);
    assert_eq!(driver.lock().unwrap().list, ["USB", "HID"]);
    // Changing the kind must not flash the original at the game.
    f.op(ControllerOp::SetOutput(OutputKind::PlayStation));
    assert_eq!(driver.lock().unwrap().list, ["USB", "HID"]);
    f.op(ControllerOp::Activate(false));
    assert!(driver.lock().unwrap().list.is_empty());
}

#[test]
fn virtual_controllers_are_never_read() {
    let f = Fixture::new();
    f.identify(24, Identity::Virtual);
    let _ours = sim(24, 12);
    pause(1500);
    assert!(f.current().is_none() && f.count() == 0);
}

#[test]
fn an_unmatched_controller_is_left_alone_until_it_is_recognised() {
    let f = Fixture::new();
    f.identify(25, Identity::Unknown);
    let real = SimulatedPad::attach("Xbox", 25, 6, 11, false).unwrap();
    pause(700);
    assert!(f.current().is_none() && f.count() == 0);
    // Windows has given it a player slot by now.
    f.identify(
        25,
        Identity::XInput {
            hide: vec!["USB".into()],
        },
    );
    f.until_status(Status::Off);
    f.op(ControllerOp::Activate(true));
    f.activate();
    drop(real);
}

#[test]
fn a_slot_taken_over_by_a_virtual_controller_is_released() {
    let f = Fixture::new();
    f.identify(
        26,
        Identity::XInput {
            hide: vec!["USB".into()],
        },
    );
    let _pad = sim(26, 12);
    f.until_status(Status::Off);
    f.op(ControllerOp::Activate(true));
    f.activate();
    // One failed look must not interrupt the game.
    f.identify(26, Identity::Unknown);
    pause(6500);
    assert_eq!(f.current().unwrap().status, Status::Converting);
    f.identify(26, Identity::Virtual);
    f.until("released", |f| f.current().is_none() && !f.pad(0).1);
}

/// A real controller that Windows knows: it can be hidden, replugged, and if it is Xbox-style it
/// takes a player slot when it is connected.
struct RealController {
    bus: Arc<Bus>,
    product: u16,
    xbox: bool,
    pad: Option<SimulatedPad>,
}

impl RealController {
    fn xbox(f: &Fixture, product: u16) -> Self {
        let hide = vec![format!("USB-{product}"), format!("HID-{product}")];
        f.identify(product, Identity::XInput { hide });
        Self::new(f, product, true)
    }
    fn dinput(f: &Fixture, product: u16) -> Self {
        Self::new(f, product, false) // identified as PAD-<product>
    }
    fn new(f: &Fixture, product: u16, xbox: bool) -> Self {
        let mut c = Self {
            bus: f.bus.clone(),
            product,
            xbox,
            pad: None,
        };
        c.connect();
        c
    }
    fn connect(&mut self) {
        if self.xbox {
            let slot = self.bus.next_slot();
            self.bus
                .real_slots
                .lock()
                .unwrap()
                .insert(self.product, slot);
        }
        self.pad = Some(sim(self.product, 12));
    }
    fn disconnect(&mut self) {
        self.pad = None;
        self.bus.real_slots.lock().unwrap().remove(&self.product);
    }
    fn slot(&self) -> Option<u8> {
        self.bus
            .real_slots
            .lock()
            .unwrap()
            .get(&self.product)
            .copied()
    }
    fn sim(&self) -> &SimulatedPad {
        self.pad.as_ref().unwrap()
    }

    /// Does what the helper service does with the next request, and returns it.
    fn serve(&mut self, f: &Fixture) -> Hold {
        f.until("a request", |f| !f.bus.replugs.lock().unwrap().is_empty());
        let (ids, hold) = f.bus.replugs.lock().unwrap().remove(0);
        assert!(
            ids.iter().all(|id| id.ends_with(&self.product.to_string())),
            "{ids:?}"
        );
        let freed = self.slot();
        self.disconnect();
        pause(200);
        if hold == Hold::UntilSlotTaken {
            f.until("the slot is taken", |f| {
                f.virtual_players().contains(&freed)
            });
        }
        self.connect();
        hold
    }
}

impl Drop for RealController {
    fn drop(&mut self) {
        self.disconnect();
    }
}

impl Fixture {
    /// Starts with `HidHide` installed and returns its state.
    fn with_hidhide() -> (Self, Arc<Mutex<Hidden>>) {
        let mut f = Self::new();
        let driver = Arc::new(Mutex::new(Hidden::default()));
        f.restart_with(&driver);
        (f, driver)
    }
    fn restart_with(&mut self, driver: &Arc<Mutex<Hidden>>) {
        let d = driver.clone();
        let open = Box::new(
            move || -> Result<Option<Box<dyn HidHideSession>>, Problem> {
                Ok(Some(Box::new(Session(d.clone()))))
            },
        );
        let state = self.dir.path().join("hidden-devices.json");
        self.start(Some(DeviceHider::new(
            open,
            state,
            Some("app".into()),
            Box::new(|_| {}),
        )));
    }
    /// Player slots of the virtual pads that are plugged in.
    fn virtual_players(&self) -> Vec<Option<u8>> {
        let slots = self.bus.virtual_slots.lock().unwrap();
        let pads = self.bus.pads.lock().unwrap();
        slots
            .iter()
            .zip(&*pads)
            .filter(|(_, p)| p.1)
            .map(|(s, _)| *s)
            .collect()
    }
}

#[test]
fn only_the_activated_original_is_hidden_and_everything_is_undone() {
    let (mut f, driver) = Fixture::with_hidhide();
    let _xbox = RealController::xbox(&f, 30);
    let hidden = |d: &Arc<Mutex<Hidden>>| d.lock().unwrap().list.clone();
    f.activate();
    let _other = RealController::dinput(&f, 130);
    f.until("hidden", |_| hidden(&driver) == ["USB-30", "HID-30"]);
    pause(500);
    assert_eq!(hidden(&driver), ["USB-30", "HID-30"]);

    // Off or closed, everything is as it was. On again, the choice still stands.
    f.run(EngineOp::SetActive(false));
    assert!(hidden(&driver).is_empty() && f.virtual_players().is_empty());
    f.run(EngineOp::SetActive(true));
    f.until("hidden again", |_| hidden(&driver).len() == 2);
    f.engine = None;
    assert!(hidden(&driver).is_empty() && f.virtual_players().is_empty());
    assert!(!driver.lock().unwrap().active);
}

#[test]
fn reconnecting_by_hand_makes_the_virtual_controller_player_one() {
    let (f, _driver) = Fixture::with_hidhide();
    let mut xbox = RealController::xbox(&f, 32);
    f.ask();
    f.until("second", |f| f.current().is_some_and(|c| c.behind_original));
    assert!(f.virtual_players() == [Some(1)] && f.bus.replugs.lock().unwrap().is_empty());
    xbox.disconnect();
    f.until("moved up", |f| f.virtual_players() == [Some(0)]);
}

#[test]
fn with_the_helper_the_virtual_controller_comes_first_by_itself() {
    let (mut f, driver) = Fixture::with_hidhide();
    f.bus.helper.store(true, SeqCst);
    f.restart_with(&driver);
    let mut xbox = RealController::xbox(&f, 33);
    f.ask();
    f.until_status(Status::Replugging);
    // Hidden before it comes back, and no virtual controller beside it yet.
    assert!(driver.lock().unwrap().list == ["USB-33", "HID-33"] && f.count() == 0);
    assert_eq!(xbox.serve(&f), Hold::UntilSlotTaken);
    f.activate();
    let now = f.current().unwrap();
    assert!(now.hidden && !now.behind_original);
    assert_eq!(
        (f.virtual_players(), xbox.slot(), f.count()),
        (vec![Some(0)], Some(1), 1)
    );
    f.expect(xbox.sim(), 1, button::A);
    pause(1500);
    assert!(f.bus.replugs.lock().unwrap().is_empty()); // once is enough

    // Closing the app hands the original back, as player 1.
    f.engine = None;
    assert!(driver.lock().unwrap().list.is_empty() && f.virtual_players().is_empty());
    let (ids, hold) = f.bus.replugs.lock().unwrap().remove(0);
    assert_eq!(
        (ids, hold),
        (vec!["USB-33".into(), "HID-33".into()], Hold::Brief)
    );
    xbox.disconnect();
    xbox.connect();
    assert_eq!(xbox.slot(), Some(0));
}

#[test]
fn no_virtual_controller_without_a_real_one() {
    let (mut f, driver) = Fixture::with_hidhide();
    f.bus.helper.store(true, SeqCst);
    f.restart_with(&driver);
    let mut xbox = RealController::xbox(&f, 34);
    f.ask();
    xbox.serve(&f);
    f.activate();
    xbox.disconnect();
    f.until("gone after a short wait", |f| {
        f.virtual_players().is_empty()
    });
    pause(1500);
    assert!(f.virtual_players().is_empty());
    // And it works the same the next time.
    xbox.connect();
    assert_eq!(xbox.serve(&f), Hold::UntilSlotTaken);
    f.activate();
    assert_eq!((f.virtual_players(), xbox.slot()), (vec![Some(0)], Some(1)));
}

#[test]
fn games_that_already_read_a_dinput_controller_lose_it_once() {
    let (mut f, driver) = Fixture::with_hidhide();
    f.bus.helper.store(true, SeqCst);
    f.restart_with(&driver);
    let mut pad = RealController::dinput(&f, 35);
    f.ask();
    assert_eq!(pad.serve(&f), Hold::Brief);
    f.activate();
    f.expect(pad.sim(), 1, button::A);
    // The virtual controller stayed plugged in, and it does not go round in circles.
    pause(1500);
    assert!(f.count() == 1 && f.bus.replugs.lock().unwrap().is_empty());

    // The main switch gives it back the same way.
    f.run(EngineOp::SetActive(false));
    assert!(driver.lock().unwrap().list.is_empty());
    assert_eq!(pad.serve(&f), Hold::Brief);
    f.until_status(Status::Paused);
    pause(500);
    assert!(f.virtual_players().is_empty() && f.bus.replugs.lock().unwrap().is_empty());
}

#[test]
fn switching_one_controller_off_gives_only_that_one_back() {
    let (mut f, driver) = Fixture::with_hidhide();
    f.bus.helper.store(true, SeqCst);
    f.restart_with(&driver);
    let mut xbox = RealController::xbox(&f, 36);
    f.ask();
    xbox.serve(&f);
    f.activate();
    f.op(ControllerOp::Activate(false));
    assert_eq!(xbox.serve(&f), Hold::Brief);
    f.until_status(Status::Off);
    assert!(xbox.slot() == Some(0) && driver.lock().unwrap().list.is_empty());
}

#[test]
fn a_controller_that_cannot_be_replugged_is_used_anyway() {
    let (mut f, driver) = Fixture::with_hidhide();
    f.bus.helper.store(true, SeqCst);
    f.restart_with(&driver);
    let xbox = RealController::xbox(&f, 37);
    f.ask();
    f.until_status(Status::Replugging); // and nobody answers
    let deadline = Instant::now() + Duration::from_secs(9);
    while f.current().unwrap().status != Status::Converting {
        assert!(Instant::now() < deadline);
        pause(20);
    }
    assert!(f.current().unwrap().behind_original);
    f.expect(xbox.sim(), 1, button::A);
    assert_eq!(f.bus.replugs.lock().unwrap().len(), 1); // not asked again and again
}

#[test]
fn installing_the_helper_while_playing_takes_effect() {
    let (f, _driver) = Fixture::with_hidhide();
    let mut xbox = RealController::xbox(&f, 38);
    f.ask();
    f.until("second", |f| {
        f.current().is_some_and(|c| c.behind_original && c.hidden)
    });
    f.bus.helper.store(true, SeqCst);
    assert_eq!(xbox.serve(&f), Hold::UntilSlotTaken);
    f.until("first", |f| f.current().is_some_and(|c| c.slot == Some(0)));
    assert_eq!((f.virtual_players(), xbox.slot()), (vec![Some(0)], Some(1)));
}

#[test]
fn a_playstation_output_does_not_wait_for_a_player_slot() {
    let (mut f, driver) = Fixture::with_hidhide();
    f.bus.helper.store(true, SeqCst);
    f.restart_with(&driver);
    let mut xbox = RealController::xbox(&f, 39);
    f.ask();
    xbox.serve(&f);
    f.activate();
    f.op(ControllerOp::SetOutput(OutputKind::PlayStation));
    f.until("PlayStation", |f| f.virtual_players() == [None]);
    pause(500);
    assert!(f.bus.replugs.lock().unwrap().is_empty());
    // Player 1 is still free, so going back needs no replugging either.
    f.op(ControllerOp::SetOutput(OutputKind::Xbox));
    f.until("Xbox", |f| f.virtual_players() == [Some(0)]);
    assert!(f.bus.replugs.lock().unwrap().is_empty() && xbox.slot() == Some(1));
}

#[test]
fn a_gamepad_stays_listed_while_it_is_replugged() {
    let (mut f, driver) = Fixture::with_hidhide();
    f.bus.helper.store(true, SeqCst);
    f.restart_with(&driver);
    let mut xbox = RealController::xbox(&f, 40);
    f.ask();
    f.until("a request", |f| f.bus.replugs.lock().unwrap().len() == 1);
    let key = f.current().unwrap().key;
    f.bus.replugs.lock().unwrap().clear();
    xbox.disconnect();
    pause(400);
    let away = f.current().expect("still listed");
    assert_eq!((away.key, away.status), (key, Status::Replugging));
    f.until("the slot is taken", |f| f.virtual_players() == [Some(0)]);
    xbox.connect();
    f.until_status(Status::Converting);
    assert_eq!(f.state().controllers.len(), 1);

    // Unplugged for real, it is gone at once.
    xbox.disconnect();
    f.until("gone", |f| f.state().controllers.is_empty());
}

#[test]
fn hidhide_installed_while_running_hides_nothing_until_the_app_starts_again() {
    let mut f = Fixture::new();
    let driver = Arc::new(Mutex::new(Hidden::default()));
    let installed = Arc::new(AtomicBool::new(false));
    let (d, i) = (driver.clone(), installed.clone());
    let open = Box::new(
        move || -> Result<Option<Box<dyn HidHideSession>>, Problem> {
            Ok(i.load(SeqCst)
                .then(|| Box::new(Session(d.clone())) as Box<dyn HidHideSession>))
        },
    );
    let state = f.dir.path().join("hidden-devices.json");
    f.start(Some(DeviceHider::new(
        open,
        state,
        Some("app".into()),
        Box::new(|_| {}),
    )));
    f.bus.helper.store(true, SeqCst);
    let mut pad = RealController::dinput(&f, 41);
    f.activate();
    assert!(!f.state().restart_needed);

    // The driver appears while the gamepad is in use. The gamepad keeps working.
    installed.store(true, SeqCst);
    let deadline = Instant::now() + Duration::from_secs(12);
    while !f.state().restart_needed {
        assert!(Instant::now() < deadline);
        assert!(driver.lock().unwrap().list.is_empty() && f.bus.replugs.lock().unwrap().is_empty());
        pause(20);
    }
    f.expect(pad.sim(), 1, button::A);

    // The next copy is known, so it hides the original and takes over.
    pad.disconnect(); // simulated ones do not outlast the engine
    f.restart_with(&driver);
    pad.connect();
    f.until("hidden", |_| driver.lock().unwrap().list == ["PAD-41"]);
    assert_eq!(pad.serve(&f), Hold::Brief);
    f.until_status(Status::Converting);
    f.expect(pad.sim(), 1, button::A);
    assert!(!f.state().restart_needed);
}

#[test]
fn an_original_hidden_from_this_app_too_is_shown_again() {
    let (mut f, driver) = Fixture::with_hidhide();
    f.bus.helper.store(true, SeqCst);
    f.restart_with(&driver);
    let mut pad = RealController::dinput(&f, 42);
    f.ask();
    f.until("a request", |f| f.bus.replugs.lock().unwrap().len() == 1);
    // It goes away, and comes back out of reach.
    f.bus.replugs.lock().unwrap().clear();
    pad.disconnect();
    f.bus.stranger.store(true, SeqCst);
    f.until("shown again", |f| {
        driver.lock().unwrap().list.is_empty() && f.state().restart_needed
    });
    assert_eq!(f.current().unwrap().status, Status::Replugging); // never missing from the list
    let (ids, hold) = f.bus.replugs.lock().unwrap().remove(0);
    assert_eq!((ids, hold), (vec!["PAD-42".into()], Hold::Brief));
    pad.connect();
    f.until_status(Status::Converting);
    f.expect(pad.sim(), 1, button::A);
    pause(2500);
    assert!(driver.lock().unwrap().list.is_empty() && f.bus.replugs.lock().unwrap().is_empty());
}
