//! The engine thread.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::panic::AssertUnwindSafe;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::hider::DeviceHider;
use super::identity::{DeviceInfo, Identify, Identity};
use super::pads::{PadFactory, VirtualPad};
use super::replug::{Hold, Replug};
use super::sdl::{self, DeviceEvent, Id, OpenDevice, Sdl};
use super::store::SettingsStore;
use super::{
    Battery, Command, ControllerOp, ControllerSnapshot, EngineOp, Facts, LayoutSource, Side,
    Snapshot, Status, TestSnapshot,
};
use crate::domain::calibration::{Measure, Outcome, Session};
use crate::domain::capture::Capture;
use crate::domain::connection::{Connection, connection};
use crate::domain::controls::control;
use crate::domain::mapping::{self, Bindings, Note};
use crate::domain::motion::Motion;
use crate::domain::output::OutputKind;
use crate::domain::problem::Problem;
use crate::domain::rate::Rate;
use crate::domain::report::{PadReport, SdlState};
use crate::domain::settings::{AppSettings, ControllerSettings};
use crate::domain::{device_path, fallback};
use crate::platform;

/// Resting axis values are only trustworthy once the controller has sent a few reports.
const SETTLE: Duration = Duration::from_millis(300);
const DRIVER_RETRY: Duration = Duration::from_secs(3);
const DEVICE_RETRY: Duration = Duration::from_secs(2);
/// Windows needs a moment to give an Xbox-style controller its player slot, and slots can move later.
const IDENTIFY_AGAIN: Duration = Duration::from_secs(1);
const IDENTIFY_REFRESH: Duration = Duration::from_secs(5);
/// An unmatched controller is only listed once Windows has had time to settle.
const UNKNOWN_SHOWN_AFTER: Duration = Duration::from_secs(4);
/// A replugged controller is back well within this time; after that it did not work.
const REPLUG_PATIENCE: Duration = Duration::from_secs(12);
const HELPER_CHECK: Duration = Duration::from_secs(2);
/// Windows frees a player slot a moment after its controller is gone.
const SLOT_FREED: Duration = Duration::from_millis(700);
/// Another program may hold the slot in a way we cannot see, so moving up is not tried forever.
const MOVE_UP_ATTEMPTS: u8 = 2;
const BATTERY_CHECK: Duration = Duration::from_secs(10);
/// A controller that cannot be opened for this long has a problem worth telling.
const OPEN_PATIENCE: Duration = Duration::from_secs(4);
const RUMBLE_REFRESH: Duration = Duration::from_secs(1);
/// Longer than the refresh, so a long vibration has no gaps.
const RUMBLE_LASTS: u32 = 2000;
const TEST_RUMBLE_LASTS: u32 = 600;
/// How long to wait for the player to let go before the original is hidden.
const RELEASE_PATIENCE: Duration = Duration::from_secs(3);
const HIDHIDE_CHECK: Duration = Duration::from_secs(5);
/// How often to check that hidden originals are only hidden from others.
const DENIED_CHECK: Duration = Duration::from_secs(1);
const PUBLISH_EVERY: Duration = Duration::from_millis(15);
/// Games receive nothing while a button is being changed, so that must not last if the player walks away.
const CHANGE_PATIENCE: Duration = Duration::from_secs(10);

const DATABASE: &str = include_str!("../../assets/gamecontrollerdb.txt");

struct ButtonCapture {
    target: String,
    capture: Capture,
    until: Instant,
}

/// The test of one controller, which shows more than games ever need.
#[derive(Default)]
struct Test {
    sensors_on: bool,
    motion: Motion,
    gyroscope: Option<[f32; 3]>,
    accelerometer: Option<[f32; 3]>,
    /// When the gyroscope last spoke.
    turned_at: Option<u64>,
    rate: Rate,
    session: Option<(Session, Instant)>,
    outcome: Option<(Measure, Outcome)>,
}

struct Device {
    id: Id,
    info: DeviceInfo,
    key: String,
    /// Seen through `XInput`, whether real or virtual.
    is_xinput: bool,
    identity: Identity,
    next_identify: Instant,
    added_at: Instant,
    connection: Connection,
    serial: Option<String>,
    battery: Option<Battery>,
    next_battery: Instant,
    /// Since when opening it fails.
    blocked_since: Option<Instant>,
    open: Option<OpenDevice>,
    opened_at: Instant,
    next_attempt: Instant,
    next_hide: Instant,
    /// Since when hiding waits for the player to let go of everything.
    hide_since: Option<Instant>,
    layout: LayoutSource,
    /// The layout before single-button changes.
    base_mapping: String,
    mapping: String,
    facts: Facts,
    pad: Option<Box<dyn VirtualPad>>,
    slot: Option<u8>,
    hidden: bool,
    change: Option<ButtonCapture>,
    note: Option<Note>,
    test: Option<Test>,
    /// What it sends, corrected but otherwise as it is.
    state: SdlState,
    report: PadReport,
    sent: Option<PadReport>,
    rumble: (u8, u8),
    rumble_until: Instant,
}

/// A virtual pad without a controller behind it.
struct Parked {
    pad: Box<dyn VirtualPad>,
    kind: OutputKind,
    since: Instant,
    slot: Option<u8>,
    attempts: u8,
    /// How long it waits for its controller.
    patience: Duration,
}

struct Worker<'a> {
    pads: Box<dyn PadFactory>,
    hider: Option<DeviceHider>,
    identifier: Box<dyn Identify>,
    store: SettingsStore,
    settings: AppSettings,
    grace: Duration,
    output: &'a Mutex<Snapshot>,
    platform: String,
    devices: BTreeMap<Id, Device>,
    /// Virtual pads kept plugged in after a dropout, by controller key.
    parked: HashMap<String, Parked>,
    replugger: Box<dyn Replug>,
    helper_ready: bool,
    next_helper_check: Instant,
    /// Controllers being replugged, by key: since when, and since when they are gone.
    replugging: HashMap<String, (Instant, Option<Instant>)>,
    /// Controllers this app sent away for a moment, by key. They stay listed meanwhile.
    expected: HashMap<String, Instant>,
    away: HashMap<String, (ControllerSnapshot, Instant)>,
    /// Controllers that did not go away when asked. They are converted where they are.
    stubborn: HashSet<String>,
    /// What SDL knew about each model before this app changed anything.
    built_in: HashMap<String, Option<String>>,
    driver_ready: bool,
    driver_problem: Option<Problem>,
    next_driver_attempt: Instant,
    next_restore: Instant,
    restore_failed: bool,
    next_publish: Instant,
    next_hidhide_check: Instant,
    hidhide_installed: bool,
    /// `HidHide` learns a program's name when the program starts, so one that is already running
    /// when `HidHide` arrives stays a stranger, whatever is on its list.
    knows_us: bool,
    /// Since when `HidHide` is there although it was not when the app started.
    arrived: Option<Instant>,
    next_denied_check: Instant,
    /// In how many checks in a row an original was hidden from this app too.
    denied: u8,
    /// The controller whose test is open.
    testing: Option<String>,
}

#[allow(clippy::too_many_arguments)] // every part of the engine, passed once
pub fn run(
    pads: Box<dyn PadFactory>,
    hider: Option<DeviceHider>,
    identifier: Box<dyn Identify>,
    replugger: Box<dyn Replug>,
    store: SettingsStore,
    settings: AppSettings,
    grace: Duration,
    inbox: &Receiver<Command>,
    output: &Mutex<Snapshot>,
) {
    let now = Instant::now();
    let mut w = Worker {
        pads,
        hider,
        identifier,
        store,
        settings,
        grace,
        output,
        platform: String::new(),
        devices: BTreeMap::new(),
        parked: HashMap::new(),
        replugger,
        helper_ready: false,
        next_helper_check: now,
        replugging: HashMap::new(),
        expected: HashMap::new(),
        away: HashMap::new(),
        stubborn: HashSet::new(),
        built_in: HashMap::new(),
        driver_ready: false,
        driver_problem: None,
        next_driver_attempt: now,
        next_restore: now,
        restore_failed: false,
        next_publish: now,
        next_hidhide_check: now,
        hidhide_installed: false,
        knows_us: false,
        arrived: None,
        next_denied_check: now,
        denied: 0,
        testing: None,
    };
    // Undo anything a crash left hidden, and keep our own access, before opening any controller.
    if let Some(h) = &mut w.hider {
        h.restore_all();
        h.allow_this_app();
        w.knows_us = h.is_installed();
    }
    // Whatever goes wrong, controllers must be given back, and closed before SDL stops.
    let (sdl, failure) = match Sdl::start(DATABASE) {
        Err(e) => (None, Some(e)),
        Ok(sdl) => {
            w.platform.clone_from(&sdl.platform);
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| w.run(&sdl, inbox)));
            (
                Some(sdl),
                result.err().map(|panic| {
                    panic
                        .downcast_ref::<String>()
                        .cloned()
                        .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).into()))
                        .unwrap_or_else(|| "unknown error".into())
                }),
            )
        }
    };
    w.finish();
    drop(sdl);
    if failure.is_some() {
        let mut s = output.lock().unwrap_or_else(PoisonError::into_inner);
        s.failure = failure;
        s.controllers.clear();
    }
}

impl Worker<'_> {
    fn run(&mut self, sdl: &Sdl, inbox: &Receiver<Command>) {
        loop {
            for event in sdl.events(self.testing.is_some()) {
                match event {
                    DeviceEvent::Added(id) => self.add(id),
                    DeviceEvent::Removed(id) => self.remove(id),
                    DeviceEvent::Input(id, at) => self.test_of(id, |t| t.rate.see(at)),
                    DeviceEvent::Turning(id, turning, at) => self.turned(id, turning, at),
                    DeviceEvent::Acceleration(id, a, at) => self.test_of(id, |t| {
                        t.rate.see(at);
                        t.accelerometer = Some(a);
                        t.motion.accelerometer(a);
                    }),
                }
            }
            let mut done = Vec::new();
            let stop = loop {
                match inbox.try_recv() {
                    Ok((op, reply)) => {
                        self.execute(op);
                        done.push(reply);
                    }
                    Err(TryRecvError::Empty) => break false,
                    Err(TryRecvError::Disconnected) => break true,
                }
            };
            if stop {
                return;
            }
            self.tick();
            if !done.is_empty() || Instant::now() >= self.next_publish {
                self.publish();
            }
            for reply in done {
                let _ = reply.send(());
            }
        }
    }

    fn test_of(&mut self, id: Id, action: impl FnOnce(&mut Test)) {
        if let Some(t) = self.devices.get_mut(&id).and_then(|d| d.test.as_mut()) {
            action(t);
        }
    }

    fn turned(&mut self, id: Id, turning: [f32; 3], at: u64) {
        let Some(d) = self.devices.get(&id) else {
            return;
        };
        let calibration = self.settings.calibrations.get(&d.key);
        let real = calibration.map_or(turning, |c| c.turning(turning));
        self.test_of(id, |t| {
            t.rate.see(at);
            if let Some((session, _)) = &mut t.session {
                session.see_turning(turning);
            }
            if let Some(before) = t.turned_at.replace(at) {
                t.motion.gyroscope(
                    real,
                    Duration::from_nanos(at.saturating_sub(before)).as_secs_f32(),
                );
            }
            t.gyroscope = Some(real);
        });
    }

    /// Unplugs everything and gives the originals back.
    fn finish(&mut self) {
        let hidden = self.hidden();
        self.devices.clear();
        self.parked.clear();
        if let Some(h) = &mut self.hider {
            h.restore_all();
        }
        self.pads.disconnect();
        self.give_back(&hidden);
    }

    fn hidden(&self) -> Vec<String> {
        self.hider
            .as_ref()
            .map(DeviceHider::hidden)
            .unwrap_or_default()
    }

    /// Programs only look for controllers when one arrives, and an Xbox-style one gets its player
    /// number back by arriving again.
    fn give_back(&self, ids: &[String]) {
        if !ids.is_empty() && self.replugger.is_ready() {
            self.replugger.replug(ids, Hold::Brief);
        }
    }

    fn tick(&mut self) {
        self.check_helper();
        if self.settings.active {
            self.check_hiding();
            self.check_access();
            for id in self.devices.keys().copied().collect::<Vec<_>>() {
                self.with_device(id, Self::process);
            }
        }
        self.restore_if_needed();
        self.tend_idle_pads();
    }

    fn check_helper(&mut self) {
        let now = Instant::now();
        if now < self.next_helper_check {
            return;
        }
        self.next_helper_check = now + HELPER_CHECK;
        let ready = self.replugger.is_ready();
        let just_installed = ready && !self.helper_ready;
        self.helper_ready = ready;
        if just_installed && self.settings.active {
            // Controllers in use were taken over without it, so they catch up now.
            for id in self.devices.keys().copied().collect::<Vec<_>>() {
                self.with_device(id, Self::catch_up);
            }
        }
    }

    fn catch_up(&mut self, d: &mut Device) {
        if d.pad.is_none() || !d.hidden {
            return;
        }
        if self.must_replug(d) {
            (d.pad, d.slot) = (None, None); // the next round starts over, in the right order
        } else {
            let ids = d.identity.hide().to_vec();
            d.let_go();
            self.expected.insert(d.key.clone(), Instant::now());
            self.replugger.replug(&ids, Hold::Brief);
        }
    }

    fn check_hiding(&mut self) {
        let now = Instant::now();
        if self.settings.hide_original && now >= self.next_hidhide_check {
            self.next_hidhide_check = now + HIDHIDE_CHECK;
            self.hidhide_installed = self.hider.as_ref().is_some_and(DeviceHider::is_installed);
            if self.hidhide_installed && !self.knows_us {
                self.arrived.get_or_insert(now);
            }
        }
    }

    /// Hiding an original from this app as well would cut the player off, so if that happens in
    /// spite of everything, all of them are shown again at once.
    fn check_access(&mut self) {
        let now = Instant::now();
        if !self.knows_us || now < self.next_denied_check {
            return;
        }
        self.next_denied_check = now + DENIED_CHECK;
        let hidden = self.hidden();
        if !hidden.iter().any(|id| self.identifier.is_denied(id)) {
            self.denied = 0;
            return;
        }
        self.denied += 1;
        if self.denied >= 2 {
            self.knows_us = false;
            self.arrived = Some(now);
            self.show_originals();
            self.give_back(&hidden);
        }
    }

    /// Whether to start the app again, so that `HidHide` gets to know it.
    fn restart_needed(&self) -> bool {
        let settled = |since: Instant| self.denied > 0 || since.elapsed() >= HIDHIDE_CHECK;
        self.settings.active && self.settings.hide_original && self.arrived.is_some_and(settled)
    }

    /// Whether games can be kept from seeing the originals, so every controller can go through here.
    fn takes_over(&self) -> bool {
        self.settings.hide_original && self.hidhide_installed && self.knows_us
    }

    /// Looks after the virtual pads that no controller is using right now.
    fn tend_idle_pads(&mut self) {
        let now = Instant::now();
        self.fill_freed_slots(now);
        self.replugging
            .retain(|_, (since, _)| now - *since < REPLUG_PATIENCE);
        for p in self.parked.values_mut() {
            p.slot = p.pad.feedback().slot;
        }
        self.parked.retain(|_, p| now - p.since < p.patience);
        for key in self.parked.keys().cloned().collect::<Vec<_>>() {
            if let Some(p) = self.parked.remove(&key)
                && let Some(p) = self.moved_up(p, now)
            {
                self.parked.insert(key, p);
            }
        }
    }

    /// While an original is away for this, its virtual controller goes in first.
    fn fill_freed_slots(&mut self, now: Instant) {
        let due: Vec<String> = self
            .replugging
            .iter()
            .filter(|(key, (_, gone))| {
                gone.is_some_and(|gone| now - gone >= SLOT_FREED) && !self.parked.contains_key(*key)
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in due {
            if self.ensure_driver()
                && let Some(p) = self.new_idle_pad(0, REPLUG_PATIENCE)
            {
                self.parked.insert(key, p);
            }
        }
    }

    /// An Xbox-style original that is already connected holds the player number the virtual one
    /// should get, so it has to come second.
    fn must_replug(&self, d: &Device) -> bool {
        d.is_xinput
            && self.helper_ready
            && self.takes_over()
            && self.settings_for(d).output == OutputKind::Xbox
            && !self.parked.contains_key(&d.key)
            && !self.stubborn.contains(&d.key)
            // With an earlier number free, the virtual one gets it without any help.
            && !self.identifier.slot(&d.info).is_some_and(|slot| self.is_free_below(slot))
    }

    fn is_free_below(&self, slot: u8) -> bool {
        let mut taken: Vec<Option<u8>> = self.originals_with_slots().collect();
        let in_use = self.devices.values().filter(|d| d.pad.is_some());
        taken.extend(in_use.map(|d| d.slot));
        taken.extend(self.parked.values().map(|p| p.slot));
        (0..slot).any(|s| !taken.contains(&Some(s)))
    }

    /// Returns false once the controller can be converted as it is.
    fn replugs_first(&mut self, d: &mut Device, now: Instant) -> bool {
        if self.parked.contains_key(&d.key) {
            return false; // back, and its virtual controller is already in place
        }
        if let Some((since, _)) = self.replugging.get(&d.key) {
            if now - *since < REPLUG_PATIENCE / 2 {
                return true;
            }
            // Still here: something keeps Windows from letting it go.
            self.replugging.remove(&d.key);
            self.stubborn.insert(d.key.clone());
            return false;
        }
        if !self.must_replug(d) || !self.ensure_driver() {
            return false;
        }
        // Hidden before it returns, so games never see it again.
        let ids = d.identity.hide().to_vec();
        let hidden = self
            .hider
            .as_mut()
            .is_some_and(|h| ids.iter().all(|id| h.hide(id)));
        if !hidden {
            return false;
        }
        d.let_go();
        self.replugging.insert(d.key.clone(), (now, None));
        self.expected.insert(d.key.clone(), now);
        self.replugger.replug(&ids, Hold::UntilSlotTaken);
        true
    }

    /// The player slots held by real controllers, or by ones that may be real.
    fn originals_with_slots(&self) -> impl Iterator<Item = Option<u8>> {
        self.devices
            .values()
            .filter(|d| d.is_xinput && d.identity != Identity::Virtual)
            .map(|d| self.identifier.slot(&d.info))
    }

    fn new_idle_pad(&mut self, attempts: u8, patience: Duration) -> Option<Parked> {
        match self.pads.create(OutputKind::Xbox) {
            Ok(pad) => Some(Parked {
                pad,
                kind: OutputKind::Xbox,
                since: Instant::now(),
                slot: None,
                attempts,
                patience,
            }),
            Err(e) => {
                self.driver_failed(e);
                None
            }
        }
    }

    /// Windows gives out the lowest free player slot when a controller is plugged in. If one below
    /// this pad has become free, it is plugged in again to take it.
    fn moved_up(&mut self, p: Parked, now: Instant) -> Option<Parked> {
        let Some(slot) = p.slot.filter(|_| p.kind == OutputKind::Xbox) else {
            return Some(p);
        };
        let free_below = self.is_free_below(slot);
        if !free_below || p.attempts >= MOVE_UP_ATTEMPTS || now - p.since < SLOT_FREED {
            return Some(p);
        }
        let (attempts, patience) = (p.attempts + 1, p.patience);
        drop(p); // its own slot has to be free too
        self.new_idle_pad(attempts, patience)
    }

    /// Lends a device out of the map, so it can be changed together with the rest of the engine.
    fn with_device(&mut self, id: Id, action: impl FnOnce(&mut Self, &mut Device)) {
        if let Some(mut d) = self.devices.remove(&id) {
            action(self, &mut d);
            self.devices.insert(id, d);
        }
    }

    fn add(&mut self, id: Id) {
        if self.devices.contains_key(&id) {
            return;
        }
        let now = Instant::now();
        let info = sdl::info(id);
        let identity = self.identifier.identify(&info);
        let connection = connection_of(&info, &identity, None);
        self.devices.insert(
            id,
            Device {
                id,
                key: key_of(&*self.identifier, &info, &identity),
                is_xinput: device_path::is_xinput(info.path.as_deref())
                    || matches!(identity, Identity::XInput { .. } | Identity::Unknown),
                identity,
                next_identify: now + IDENTIFY_AGAIN,
                added_at: now,
                info,
                connection,
                serial: None,
                battery: None,
                next_battery: now,
                blocked_since: None,
                open: None,
                opened_at: now,
                next_attempt: now,
                next_hide: now,
                hide_since: None,
                layout: LayoutSource::Guessed,
                base_mapping: String::new(),
                mapping: String::new(),
                facts: Facts::default(),
                pad: None,
                slot: None,
                hidden: false,
                change: None,
                note: None,
                test: None,
                state: SdlState::default(),
                report: PadReport::default(),
                sent: None,
                rumble: (0, 0),
                rumble_until: now,
            },
        );
    }

    fn remove(&mut self, id: Id) {
        let Some(mut d) = self.devices.remove(&id) else {
            return;
        };
        self.stubborn.remove(&d.key);
        if let Some(since) = self.expected.remove(&d.key)
            && since.elapsed() < REPLUG_PATIENCE
        {
            let mut seen = self.describe(&d);
            (seen.status, seen.slot, seen.blocked) = (Status::Replugging, None, false);
            seen.report = PadReport::default();
            self.away.insert(d.key.clone(), (seen, Instant::now()));
        }
        if let Some((_, gone)) = self.replugging.get_mut(&d.key) {
            gone.get_or_insert(Instant::now());
        }
        let Some(mut pad) = d.pad.take() else { return };
        let kind = self.settings_for(&d).output;
        // Bluetooth drops out often. Keeping the virtual pad plugged in stops games from losing the player.
        match pad.submit(&PadReport::default()) {
            Ok(_) => {
                self.parked.insert(
                    d.key,
                    Parked {
                        pad,
                        kind,
                        since: Instant::now(),
                        slot: d.slot,
                        attempts: 0,
                        patience: self.grace,
                    },
                );
            }
            Err(e) => self.driver_failed(e),
        }
    }

    fn settings_for(&self, d: &Device) -> ControllerSettings {
        self.settings
            .controllers
            .get(&d.info.guid)
            .cloned()
            .unwrap_or_default()
    }

    fn update_settings(&mut self, d: &Device, change: impl FnOnce(&mut ControllerSettings)) {
        change(
            self.settings
                .controllers
                .entry(d.info.guid.clone())
                .or_default(),
        );
        self.save();
    }

    fn save(&self) {
        if let Err(e) = self.store.save(&self.settings) {
            eprintln!("settings not saved: {e}");
        }
    }

    fn is_activated(&self, d: &Device) -> bool {
        self.settings.activated.contains(&d.key)
    }

    fn execute(&mut self, op: EngineOp) {
        match op {
            EngineOp::Poll
            | EngineOp::SetAutostart(_)
            | EngineOp::Install(_)
            | EngineOp::Uninstall
            | EngineOp::SetHelper(_) => {}
            EngineOp::SetActive(on) => {
                if on != self.settings.active {
                    self.settings.active = on;
                    self.save();
                    if !on {
                        self.release_everything();
                    }
                }
            }
            EngineOp::SetHideOriginal(on) => {
                self.settings.hide_original = on;
                self.save();
                self.next_restore = Instant::now();
            }
            EngineOp::SetTheme(theme) => {
                self.settings.theme = theme;
                self.save();
            }
            EngineOp::SetLanguage(language) => {
                self.settings.language = Some(language);
                self.save();
            }
            EngineOp::CancelChanges => {
                self.end_test();
                for d in self.devices.values_mut() {
                    d.change = None;
                }
            }
            EngineOp::Controller(key, op) => {
                // These two only change settings; the rest needs an open controller.
                let always = matches!(op, ControllerOp::Activate(_) | ControllerOp::SetOutput(_));
                let ready = |d: &&Device| {
                    d.key == key
                        && d.identity.is_convertible()
                        && (always || d.open.as_ref().is_some_and(OpenDevice::has_layout))
                };
                if let Some(id) = self.devices.values().find(ready).map(|d| d.id) {
                    self.with_device(id, |me, d| me.execute_for(d, op));
                }
            }
        }
    }

    fn execute_for(&mut self, d: &mut Device, op: ControllerOp) {
        let raw = d.open.as_ref().map(OpenDevice::raw).unwrap_or_default();
        match op {
            ControllerOp::Activate(on) => {
                if on {
                    self.settings.activated.insert(d.key.clone());
                } else {
                    self.settings.activated.remove(&d.key);
                }
                self.save();
                if !on {
                    let was_hidden = d.hidden;
                    self.stop_converting(d);
                    if was_hidden && self.helper_ready {
                        let ids = d.identity.hide().to_vec();
                        self.expected.insert(d.key.clone(), Instant::now());
                        self.give_back(&ids);
                    }
                }
            }
            ControllerOp::SetOutput(kind) => {
                if kind != self.settings_for(d).output {
                    self.update_settings(d, |s| s.output = kind);
                    // The other kind is plugged in on the next round. The original stays hidden meanwhile.
                    (d.pad, d.slot, d.note) = (None, None, None);
                    self.parked.remove(&d.key);
                }
            }
            ControllerOp::SetDeadzone(v) => {
                self.update_settings(d, |s| s.deadzone = v.clamp(0.0, 0.5))
            }
            ControllerOp::SetVibration(on) => self.update_settings(d, |s| s.vibration = on),
            ControllerOp::SetStick(side, change) => self.update_settings(d, |s| {
                change.apply(match side {
                    Side::Left => &mut s.left_stick,
                    Side::Right => &mut s.right_stick,
                });
            }),
            ControllerOp::StartChange(target) => {
                if control(&target).is_some() {
                    d.change = Some(ButtonCapture {
                        target,
                        capture: Capture::new(raw),
                        until: Instant::now() + CHANGE_PATIENCE,
                    });
                    d.note = None;
                }
            }
            ControllerOp::CancelChange => (d.change, d.note) = (None, None),
            ControllerOp::SetBinding(target, binding) => {
                let now = self.settings_for(d).buttons;
                let done = mapping::assign_binding(&d.base_mapping, &now, &target, &binding);
                if let Some((changes, note)) = done {
                    self.set_changes(d, changes, Some(note));
                }
            }
            ControllerOp::ResetButton(target) => {
                let now = self.settings_for(d).buttons;
                self.set_changes(d, mapping::reset(&d.base_mapping, &now, &target), None);
            }
            ControllerOp::ResetCustomizing => {
                self.update_settings(d, |s| {
                    (s.left_stick, s.right_stick) = Default::default();
                    s.mapping = None;
                });
                self.set_changes(d, Bindings::new(), None);
            }
            ControllerOp::Test(on) => {
                self.end_test();
                if on {
                    d.test = None; // this one is not in the list right now
                    self.testing = Some(d.key.clone());
                } else {
                    d.end_test();
                }
            }
            ControllerOp::SetSensors(on) => d.set_sensors(on),
            ControllerOp::Vibrate(strong) => {
                if let Some(open) = &d.open {
                    let (large, small) = if strong { (255, 0) } else { (0, 160) };
                    open.rumble(large, small, TEST_RUMBLE_LASTS);
                }
            }
            ControllerOp::Measure(what) => {
                if let Some(t) = &mut d.test {
                    // Rolling a stick all the way round takes a little longer.
                    let time = if what == Measure::Circle { 4 } else { 2 };
                    t.session = Some((
                        Session::new(what),
                        Instant::now() + Duration::from_secs(time),
                    ));
                    t.outcome = None;
                }
            }
            ControllerOp::ResetCalibration => {
                self.settings.calibrations.remove(&d.key);
                self.save();
                if let Some(t) = &mut d.test {
                    (t.session, t.outcome) = (None, None);
                }
            }
            ControllerOp::Recentre => {
                if let Some(t) = &mut d.test {
                    t.motion.recentre();
                }
            }
        }
    }

    fn end_test(&mut self) {
        self.testing = None;
        for d in self.devices.values_mut() {
            d.end_test();
        }
    }

    /// Starts the test once the controller is open, also after a dropout, and keeps it going.
    fn tend_test(&mut self, d: &mut Device, raw: &SdlState, now: Instant) {
        if self.testing.as_ref() != Some(&d.key) {
            return;
        }
        let quiet = self.sensors_change_the_original(d);
        if d.test.is_none() {
            d.test = Some(Test::default());
            if !quiet {
                d.set_sensors(true);
            }
        }
        let Some(t) = &mut d.test else { return };
        let Some((session, until)) = &mut t.session else {
            return;
        };
        session.see(raw);
        if now < *until {
            return;
        }
        let mut calibration = self
            .settings
            .calibrations
            .get(&d.key)
            .cloned()
            .unwrap_or_default();
        let outcome = session.finish(&mut calibration);
        t.outcome = Some((session.what, outcome));
        t.session = None;
        if outcome == Outcome::Done {
            self.settings
                .calibrations
                .insert(d.key.clone(), calibration);
            self.save();
        }
    }

    /// Over Bluetooth, a PlayStation controller starts to send another kind of report when its
    /// motors or sensors are used, and keeps doing so until it is switched off. Games that read it
    /// directly may not understand that, so it only happens when the player asks for it.
    fn sensors_change_the_original(&self, d: &Device) -> bool {
        d.facts.family == super::Family::PlayStation
            && d.connection == Connection::Bluetooth
            && d.pad.is_none()
    }

    fn process(&mut self, d: &mut Device) {
        let now = Instant::now();
        if d.is_xinput && !self.keep_identified(d, now) {
            return;
        }
        if !d.identity.is_convertible() {
            return;
        }
        if d.open.is_none() {
            // Opening can fail while another program holds the controller, so it is tried again later.
            if now < d.next_attempt {
                return;
            }
            d.next_attempt = now + DEVICE_RETRY;
            d.open = OpenDevice::open(d.id);
            d.opened_at = now;
            d.learn_about(now);
        }
        let Some(open) = &d.open else { return };
        if !open.has_layout() {
            if now - d.opened_at < SETTLE {
                return;
            }
            self.apply_layout(d);
        }
        let Some(open) = d.open.as_ref().filter(|o| o.has_layout()) else {
            return;
        };

        if now >= d.next_battery {
            d.next_battery = now + BATTERY_CHECK;
            d.battery = open.battery();
        }

        let sent = open.state();
        let calibration = self.settings.calibrations.get(&d.key);
        d.state = calibration.map_or(sent, |c| c.apply(sent));
        self.tend_test(d, &sent, now);

        // Games must not react while the player is choosing a button.
        d.report = PadReport::default();
        if d.change.is_some() {
            self.update_change(d);
        } else {
            let default = ControllerSettings::default();
            let s = self
                .settings
                .controllers
                .get(&d.info.guid)
                .unwrap_or(&default);
            d.report = PadReport::from_sdl(d.state, s.deadzone, &s.left_stick, &s.right_stick);
        }

        if !self.is_activated(d) {
            return;
        }
        if d.pad.is_none() && (self.replugs_first(d, now) || !self.start_converting(d)) {
            return;
        }
        if d.sent != Some(d.report) {
            self.submit(d);
        }
        self.hide_if_needed(d);
        refresh_feedback(d, self.settings_for(d).vibration);
    }

    /// `XInput` names a player slot, not a device, so what sits in it is checked again now and then.
    /// Returns false if the controller turned out to be another one.
    fn keep_identified(&mut self, d: &mut Device, now: Instant) -> bool {
        if now < d.next_identify {
            return true;
        }
        let identity = self.identifier.identify(&d.info);
        let settled = identity != Identity::Unknown;
        d.next_identify = now
            + if settled {
                IDENTIFY_REFRESH
            } else {
                IDENTIFY_AGAIN
            };
        // A single failed look says little; only a different answer counts.
        if identity == d.identity || (d.identity.is_convertible() && identity == Identity::Unknown)
        {
            return true;
        }
        self.stop_converting(d);
        d.let_go();
        d.key = key_of(&*self.identifier, &d.info, &identity);
        d.identity = identity;
        false
    }

    fn update_change(&mut self, d: &mut Device) {
        let (Some(change), Some(open)) = (&mut d.change, &d.open) else {
            return;
        };
        let default = ControllerSettings::default();
        let s = self
            .settings
            .controllers
            .get(&d.info.guid)
            .unwrap_or(&default);
        let current = s.buttons.clone();
        let now = Instant::now();
        if !change.capture.update(&open.raw()) {
            if now >= change.until {
                d.note = Some(Note::NothingPressed {
                    target: change.target.clone(),
                });
                d.change = None;
            }
            return;
        }
        let done = mapping::assign_pressed(
            &d.base_mapping,
            &current,
            &change.target,
            &change.capture,
            d.layout != LayoutSource::Guessed,
        );
        match done {
            Ok((changes, note)) => self.set_changes(d, changes, Some(note)),
            Err(note) => {
                change.capture.clear();
                change.until = now + CHANGE_PATIENCE;
                d.note = Some(note);
            }
        }
    }

    fn set_changes(&mut self, d: &mut Device, changes: Bindings, note: Option<Note>) {
        (d.change, d.note) = (None, note);
        let before = d.mapping.clone();
        self.update_settings(d, |s| s.buttons = changes);
        self.apply_layout(d);
        // What was measured belongs to the inputs that were the sticks and triggers.
        if before != d.mapping
            && let Some(c) = self.settings.calibrations.get_mut(&d.key)
        {
            c.forget_controls();
            if c.is_empty() {
                self.settings.calibrations.remove(&d.key);
            }
            self.save();
        }
    }

    fn apply_layout(&mut self, d: &mut Device) {
        let s = self.settings_for(d);
        // SDL keeps the last mapping per model, so a guess must not come back later looking like a known layout.
        let built_in = self
            .built_in
            .entry(d.info.guid.clone())
            .or_insert_with(|| sdl::known_mapping(d.id))
            .clone();
        let Some(open) = &mut d.open else { return };
        (d.base_mapping, d.layout) = if let Some(custom) = s.mapping {
            (custom, LayoutSource::Custom)
        } else if let Some(known) = built_in {
            (known, LayoutSource::Known)
        } else {
            let axes = open.raw().axes;
            let guess = fallback::mapping(
                &d.info.guid,
                &d.info.name,
                &axes,
                open.buttons,
                open.hats,
                &self.platform,
            );
            (guess, LayoutSource::Guessed)
        };
        d.mapping = mapping::apply(&d.base_mapping, &s.buttons);
        open.set_layout(&d.mapping);
        d.facts = open.facts();
    }

    fn start_converting(&mut self, d: &mut Device) -> bool {
        if !self.ensure_driver() {
            return false;
        }
        let kind = self.settings_for(d).output;
        if let Some(parked) = self.parked.remove(&d.key).filter(|p| p.kind == kind) {
            (d.pad, d.slot) = (Some(parked.pad), parked.slot);
        } else {
            match self.pads.create(kind) {
                Ok(pad) => d.pad = Some(pad),
                Err(e) => {
                    self.driver_failed(e);
                    return false;
                }
            }
        }
        (d.sent, d.hide_since) = (None, None);
        self.replugging.remove(&d.key);
        true
    }

    fn stop_converting(&mut self, d: &mut Device) {
        if d.pad.take().is_none() {
            return;
        }
        d.slot = None;
        if d.hidden
            && let Some(h) = &mut self.hider
        {
            // Every part is tried, even if one fails.
            d.hidden = d.identity.hide().iter().filter(|id| !h.unhide(id)).count() > 0;
        }
    }

    fn release_everything(&mut self) {
        let now = Instant::now();
        let hidden = self.hidden();
        if self.helper_ready {
            let sent_away = self.devices.values().filter(|d| d.hidden);
            self.expected
                .extend(sent_away.map(|d| (d.key.clone(), now)));
        }
        for id in self.devices.keys().copied().collect::<Vec<_>>() {
            self.with_device(id, |me, d| {
                me.stop_converting(d);
                d.let_go();
            });
        }
        self.disconnect_driver();
        self.driver_problem = None;
        self.replugging.clear();
        self.next_driver_attempt = now;
        self.show_originals();
        self.give_back(&hidden);
    }

    fn ensure_driver(&mut self) -> bool {
        let now = Instant::now();
        if !self.driver_ready && now >= self.next_driver_attempt {
            self.next_driver_attempt = now + DRIVER_RETRY;
            self.driver_problem = self.pads.connect().err();
            self.driver_ready = self.driver_problem.is_none();
        }
        self.driver_ready
    }

    /// Every virtual pad shares the driver connection, so all of them have to be recreated.
    fn driver_failed(&mut self, problem: Problem) {
        for id in self.devices.keys().copied().collect::<Vec<_>>() {
            self.with_device(id, Self::stop_converting);
        }
        self.disconnect_driver();
        self.driver_problem = Some(problem);
        self.next_driver_attempt = Instant::now() + DRIVER_RETRY;
    }

    fn disconnect_driver(&mut self) {
        self.parked.clear();
        self.pads.disconnect();
        self.driver_ready = false;
    }

    fn submit(&mut self, d: &mut Device) {
        let Some(pad) = &mut d.pad else { return };
        match pad.submit(&d.report) {
            Ok(true) => d.sent = Some(d.report),
            Ok(false) => {}
            Err(e) => {
                self.stop_converting(d);
                self.driver_failed(e);
            }
        }
    }

    fn hide_if_needed(&mut self, d: &mut Device) {
        let now = Instant::now();
        let wanted = self.settings.hide_original && self.knows_us;
        if !wanted || d.pad.is_none() || d.hidden || now < d.next_hide {
            return;
        }
        // Games would be left without any controller while the virtual one is not there yet.
        if d.sent.is_none() {
            return;
        }
        // They keep the last state they saw of the original, so nothing should be held just then.
        let since = *d.hide_since.get_or_insert(now);
        if d.report != PadReport::default() && now - since < RELEASE_PATIENCE {
            return;
        }
        d.next_hide = now + DEVICE_RETRY;
        let Some(h) = &mut self.hider else { return };
        let ids = d.identity.hide().to_vec();
        let known = h.hidden();
        d.hidden = !ids.is_empty() && ids.iter().all(|id| h.hide(id));
        // Hiding only stops programs from opening it. One that did so earlier has to lose it once.
        if d.hidden && self.helper_ready && ids.iter().any(|id| !known.contains(id)) {
            d.let_go();
            self.expected.insert(d.key.clone(), Instant::now());
            self.replugger.replug(&ids, Hold::Brief);
        }
    }

    /// Keeps trying while nothing should be hidden, since another program can be holding `HidHide`.
    fn restore_if_needed(&mut self) {
        if self.settings.active && self.settings.hide_original {
            self.restore_failed = false;
            return;
        }
        let now = Instant::now();
        let Some(h) = self.hider.as_ref().filter(|_| now >= self.next_restore) else {
            return;
        };
        if !h.has_changes() {
            return;
        }
        let hidden = self.hidden();
        self.show_originals();
        if !self.restore_failed {
            self.give_back(&hidden);
        }
    }

    fn show_originals(&mut self) {
        self.next_restore = Instant::now() + DEVICE_RETRY;
        let Some(h) = &mut self.hider else { return };
        self.restore_failed = !h.restore_all();
        if !self.restore_failed {
            for d in self.devices.values_mut() {
                d.hidden = false;
            }
        }
    }

    fn publish(&mut self) {
        let now = Instant::now();
        self.next_publish = now + PUBLISH_EVERY;

        let back: Vec<&String> = self.devices.values().map(|d| &d.key).collect();
        self.away
            .retain(|key, (_, since)| since.elapsed() < REPLUG_PATIENCE && !back.contains(&key));
        let controllers: Vec<_> = self
            .devices
            .values()
            .filter(|d| self.is_listed(d, now))
            .map(|d| self.describe(d))
            .chain(self.away.values().map(|(seen, _)| seen.clone()))
            .collect();

        let hiding = self.settings.active && self.settings.hide_original;
        let hide_problem = self
            .hider
            .as_ref()
            .filter(|_| hiding || self.restore_failed)
            .and_then(DeviceHider::last_error)
            .cloned();

        let mut s = self.output.lock().unwrap_or_else(PoisonError::into_inner);
        *s = Snapshot {
            active: self.settings.active,
            hide_original: self.settings.hide_original,
            helper_ready: self.helper_ready,
            windows: platform::WINDOWS,
            driver_problem: self.driver_problem.clone(),
            hide_problem,
            hidhide_installed: self.hidhide_installed,
            restart_needed: self.restart_needed(),
            crash_guard_problem: platform::crash_guard_problem(),
            autostart: s.autostart,
            can_uninstall: s.can_uninstall,
            theme: self.settings.theme,
            language: super::language(&self.settings),
            failure: None,
            controllers,
        };
    }

    /// Virtual controllers are not the player's. An unmatched one might be ours, so it has to
    /// outlast the wait, and its slot must not be one we could be using.
    fn is_listed(&self, d: &Device, now: Instant) -> bool {
        match d.identity {
            Identity::Virtual => false,
            Identity::Ordinary { .. } | Identity::XInput { .. } => true,
            Identity::Unknown => {
                let slot = self.identifier.slot(&d.info);
                let ours = |used: Option<u8>| used.is_none() || used == slot;
                let in_use = self
                    .devices
                    .values()
                    .filter(|o| o.pad.is_some() && self.settings_for(o).output == OutputKind::Xbox)
                    .map(|o| o.slot);
                let parked = self
                    .parked
                    .values()
                    .filter(|p| p.kind == OutputKind::Xbox)
                    .map(|p| p.slot);
                now - d.added_at >= UNKNOWN_SHOWN_AFTER && !in_use.chain(parked).any(ours)
            }
        }
    }

    fn describe(&self, d: &Device) -> ControllerSnapshot {
        let s = self.settings_for(d);
        let open = d.open.as_ref();
        let status = if !self.settings.active {
            Status::Paused
        } else if !d.identity.is_convertible() {
            Status::Off
        } else if self.replugging.contains_key(&d.key) && d.pad.is_none() {
            Status::Replugging
        } else if !open.is_some_and(OpenDevice::has_layout) {
            Status::Preparing
        } else if !self.is_activated(d) {
            Status::Off
        } else if d.pad.is_none() {
            Status::WaitingForDriver
        } else {
            Status::Converting
        };
        ControllerSnapshot {
            key: d.key.clone(),
            name: d.info.name.clone(),
            vendor_id: d.info.vendor_id,
            product_id: d.info.product_id,
            status,
            activated: self.is_activated(d),
            connection: d.connection,
            serial: d.serial.clone(),
            battery: d.battery,
            blocked: self.settings.active
                && d.blocked_since
                    .is_some_and(|since| since.elapsed() >= OPEN_PATIENCE),
            xinput: d.is_xinput,
            convertible: d.identity.is_convertible(),
            behind_original: d.is_xinput
                && d.pad.is_some()
                && s.output == OutputKind::Xbox
                && d.slot > self.identifier.slot(&d.info)
                && self.identifier.slot(&d.info).is_some(),
            output: s.output,
            layout: d.layout,
            // While converted, the player number is the virtual controller's.
            slot: if d.pad.is_some() {
                d.slot
            } else {
                self.identifier.slot(&d.info)
            },
            hidden: d.hidden,
            deadzone: s.deadzone,
            vibration: s.vibration,
            report: d.report,
            waiting_for: d.change.as_ref().map(|c| c.target.clone()),
            note: d.note.clone(),
            bindings: mapping::effective(&d.base_mapping, &s.buttons),
            automatic: mapping::effective(&d.base_mapping, &Bindings::new()),
            facts: d.facts.clone(),
            test: d.test.as_ref().zip(open).map(|(t, open)| TestSnapshot {
                state: d.state,
                extras: open.extras(&d.facts),
                raw: open.raw(),
                touches: open.touches(&d.facts),
                sensors_on: t.sensors_on,
                gyroscope: t.gyroscope,
                accelerometer: t.accelerometer,
                orientation: t.turned_at.map(|_| t.motion.degrees()),
                rate: t.rate.hertz(sdl::time()),
                measuring: t.session.as_ref().map(|(s, _)| s.what),
                outcome: t.outcome,
                calibrated: self.settings.calibrations.contains_key(&d.key),
            }),
            left_stick: s.left_stick,
            right_stick: s.right_stick,
            axes: open.map_or(0, |o| o.axes),
            buttons: open.map_or(0, |o| o.buttons),
            hats: open.map_or(0, |o| o.hats),
            path: d.info.path.clone(),
            mapping: d.mapping.clone(),
        }
    }
}

fn connection_of(info: &DeviceInfo, identity: &Identity, wireless: Option<bool>) -> Connection {
    let path = info.path.as_deref();
    let behind = identity.hide().iter().map(String::as_str);
    let places: Vec<&str> = path.into_iter().chain(behind).collect();
    connection(&places, &info.guid, wireless)
}

/// Stable across reconnects, and different for two controllers of the same model. An Xbox-style
/// controller is known by its hardware, because its path is only a player slot that can change.
fn key_of(identifier: &dyn Identify, info: &DeviceInfo, identity: &Identity) -> String {
    let place = match identity {
        Identity::XInput { hide } => hide.first().cloned(),
        _ => identifier.place(info),
    };
    format!("{}|{}", info.guid, place.unwrap_or_default())
}

impl Device {
    /// Reads what only an open controller tells.
    fn learn_about(&mut self, now: Instant) {
        let Some(open) = &self.open else {
            self.blocked_since.get_or_insert(now);
            return;
        };
        self.blocked_since = None;
        self.serial = open.serial();
        let wireless = open.is_wireless();
        self.connection = connection_of(&self.info, &self.identity, wireless);
    }

    fn set_sensors(&mut self, on: bool) {
        let available = self.facts.gyroscope || self.facts.accelerometer;
        let (Some(open), Some(t)) = (&self.open, &mut self.test) else {
            return;
        };
        if available && t.sensors_on != on {
            open.set_sensors(on);
            t.sensors_on = on;
            (t.gyroscope, t.accelerometer, t.turned_at) = (None, None, None);
        }
    }

    fn end_test(&mut self) {
        self.set_sensors(false);
        self.test = None;
    }

    /// Closes the controller and forgets what was going on with it.
    fn let_go(&mut self) {
        if let Some(open) = self.open.take()
            && self.rumble != (0, 0)
        {
            open.rumble(0, 0, 0);
        }
        self.rumble = (0, 0);
        (self.change, self.note, self.test) = (None, None, None);
        (self.report, self.state) = Default::default();
        let now = Instant::now();
        (self.next_attempt, self.next_hide) = (now, now);
    }
}

/// `XInput` rumble lasts until changed but SDL's is timed, so it is renewed while active.
fn refresh_feedback(d: &mut Device, vibration: bool) {
    let (Some(pad), Some(open)) = (&mut d.pad, &d.open) else {
        return;
    };
    let f = pad.feedback();
    d.slot = f.slot;
    let wanted = if vibration {
        (f.large_motor, f.small_motor)
    } else {
        (0, 0)
    };
    let now = Instant::now();
    if wanted == d.rumble && (wanted == (0, 0) || now < d.rumble_until) {
        return;
    }
    d.rumble = wanted;
    d.rumble_until = now + RUMBLE_REFRESH;
    open.rumble(wanted.0, wanted.1, RUMBLE_LASTS);
}
