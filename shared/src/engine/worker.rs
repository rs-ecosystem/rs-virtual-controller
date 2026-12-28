//! The engine thread.

use std::collections::{BTreeMap, HashMap};
use std::panic::AssertUnwindSafe;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::hider::DeviceHider;
use super::pads::{PadFactory, VirtualPad};
use super::sdl::{self, DeviceEvent, Id, OpenDevice, Sdl};
use super::store::SettingsStore;
use super::{
    Command, ControllerOp, ControllerSnapshot, EngineOp, LayoutSource, Side, Snapshot, Status,
    WizardSnapshot,
};
use crate::domain::button_changes::{self, Change, Changes};
use crate::domain::capture::Capture;
use crate::domain::recorder::Recorder;
use crate::domain::report::XboxReport;
use crate::domain::settings::{AppSettings, ControllerSettings};
use crate::domain::{device_path, fallback};
use crate::platform;

/// Resting axis values are only trustworthy once the controller has sent a few reports.
const SETTLE: Duration = Duration::from_millis(300);
const DRIVER_RETRY: Duration = Duration::from_secs(3);
const DEVICE_RETRY: Duration = Duration::from_secs(2);
const RUMBLE_REFRESH: Duration = Duration::from_secs(1);
const HIDHIDE_CHECK: Duration = Duration::from_secs(5);
const PUBLISH_EVERY: Duration = Duration::from_millis(15);
/// Games receive nothing while a button is being changed, so that must not last if the player walks away.
const CHANGE_PATIENCE: Duration = Duration::from_secs(10);

const DATABASE: &str = include_str!("../../assets/gamecontrollerdb.txt");

struct ButtonCapture {
    target: String,
    capture: Capture,
    until: Instant,
}

struct Device {
    id: Id,
    info: sdl::Info,
    key: String,
    is_xinput: bool,
    open: Option<OpenDevice>,
    opened_at: Instant,
    next_attempt: Instant,
    next_hide: Instant,
    layout: LayoutSource,
    /// The layout before single-button changes.
    base_mapping: String,
    mapping: String,
    changes: Vec<Change>,
    pad: Option<Box<dyn VirtualPad>>,
    slot: Option<u8>,
    hidden: bool,
    wizard: Option<Recorder>,
    change: Option<ButtonCapture>,
    change_message: Option<String>,
    report: XboxReport,
    sent: Option<XboxReport>,
    rumble: (u8, u8),
    rumble_until: Instant,
}

struct Parked {
    pad: Box<dyn VirtualPad>,
    expires: Instant,
    slot: Option<u8>,
}

struct Worker<'a> {
    pads: Box<dyn PadFactory>,
    hider: Option<DeviceHider>,
    store: SettingsStore,
    settings: AppSettings,
    grace: Duration,
    output: &'a Mutex<Snapshot>,
    platform: String,
    devices: BTreeMap<Id, Device>,
    /// Virtual pads kept plugged in after a dropout, by controller key.
    parked: HashMap<String, Parked>,
    /// What SDL knew about each model before this app changed anything.
    built_in: HashMap<String, Option<String>>,
    driver_ready: bool,
    driver_problem: Option<String>,
    next_driver_attempt: Instant,
    next_restore: Instant,
    restore_failed: bool,
    next_publish: Instant,
    next_hidhide_check: Instant,
    hidhide_installed: bool,
}

pub fn run(
    pads: Box<dyn PadFactory>,
    hider: Option<DeviceHider>,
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
        store,
        settings,
        grace,
        output,
        platform: String::new(),
        devices: BTreeMap::new(),
        parked: HashMap::new(),
        built_in: HashMap::new(),
        driver_ready: false,
        driver_problem: None,
        next_driver_attempt: now,
        next_restore: now,
        restore_failed: false,
        next_publish: now,
        next_hidhide_check: now,
        hidhide_installed: false,
    };
    // Undo anything a crash left hidden, and keep our own access, before opening any controller.
    if let Some(h) = &mut w.hider {
        h.restore_all();
        h.allow_this_app();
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
                        .unwrap_or_else(|| "kesalahan tak dikenal".into())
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
            for event in sdl.events() {
                match event {
                    DeviceEvent::Added(id) => self.add(id),
                    DeviceEvent::Removed(id) => self.remove(id),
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

    /// Unplugs everything and gives the originals back.
    fn finish(&mut self) {
        self.devices.clear();
        self.parked.clear();
        if let Some(h) = &mut self.hider {
            h.restore_all();
        }
        self.pads.disconnect();
    }

    fn tick(&mut self) {
        if self.settings.active {
            for id in self.devices.keys().copied().collect::<Vec<_>>() {
                self.with_device(id, Self::process);
            }
        }
        self.restore_if_needed();
        let now = Instant::now();
        self.parked.retain(|_, p| p.expires > now);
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
        self.devices.insert(
            id,
            Device {
                id,
                key: format!("{}|{}", info.guid, info.path.as_deref().unwrap_or("")),
                is_xinput: device_path::is_xinput(info.path.as_deref()),
                info,
                open: None,
                opened_at: now,
                next_attempt: now,
                next_hide: now,
                layout: LayoutSource::Guessed,
                base_mapping: String::new(),
                mapping: String::new(),
                changes: Vec::new(),
                pad: None,
                slot: None,
                hidden: false,
                wizard: None,
                change: None,
                change_message: None,
                report: XboxReport::default(),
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
        let Some(mut pad) = d.pad.take() else { return };
        // Bluetooth drops out often. Keeping the virtual pad plugged in stops games from losing the player.
        match pad.submit(&XboxReport::default()) {
            Ok(_) => {
                self.parked.insert(
                    d.key,
                    Parked {
                        pad,
                        expires: Instant::now() + self.grace,
                        slot: d.slot,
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

    fn is_enabled(&self, d: &Device) -> bool {
        let chosen = self
            .settings
            .controllers
            .get(&d.info.guid)
            .and_then(|s| s.enabled);
        chosen.unwrap_or_else(|| looks_like_gamepad(d))
    }

    fn execute(&mut self, op: EngineOp) {
        match op {
            EngineOp::Poll | EngineOp::SetAutostart(_) | EngineOp::Install(_) => {}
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
            EngineOp::CancelChanges => {
                for d in self.devices.values_mut() {
                    d.change = None;
                }
            }
            EngineOp::Controller(key, op) => {
                let ready = |d: &&Device| {
                    d.key == key && d.open.as_ref().is_some_and(OpenDevice::has_layout)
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
            ControllerOp::SetEnabled(on) => {
                self.update_settings(d, |s| s.enabled = Some(on));
                if !on {
                    self.stop_converting(d);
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
                if button_changes::is_button(&target) && d.wizard.is_none() {
                    d.change = Some(ButtonCapture {
                        target,
                        capture: Capture::new(raw),
                        until: Instant::now() + CHANGE_PATIENCE,
                    });
                    d.change_message = None;
                }
            }
            ControllerOp::CancelChange => (d.change, d.change_message) = (None, None),
            ControllerOp::ResetButton(target) => {
                let changes =
                    button_changes::reset(&d.base_mapping, &self.settings_for(d).buttons, &target);
                self.set_changes(d, changes, None);
            }
            ControllerOp::ResetCustomizing => {
                self.update_settings(d, |s| (s.left_stick, s.right_stick) = Default::default());
                self.set_changes(d, Changes::new(), None);
            }
            ControllerOp::StartWizard => {
                d.change = None;
                d.wizard = Some(Recorder::new(raw));
            }
            ControllerOp::SkipWizardStep => {
                if let Some(w) = &mut d.wizard {
                    w.skip();
                }
                self.finish_wizard_if_complete(d);
            }
            ControllerOp::CancelWizard => d.wizard = None,
            ControllerOp::ResetLayout => {
                self.update_settings(d, |s| (s.mapping, s.buttons) = (None, Changes::new()));
                d.wizard = None;
                (d.change, d.change_message) = (None, None);
                self.apply_layout(d);
            }
        }
    }

    fn process(&mut self, d: &mut Device) {
        let now = Instant::now();
        if d.is_xinput {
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

        // Games must not react while the player is setting buttons up.
        d.report = XboxReport::default();
        if let Some(wizard) = &mut d.wizard {
            wizard.update(&open.raw());
            self.finish_wizard_if_complete(d);
        } else if d.change.is_some() {
            self.update_change(d);
        } else {
            let state = open.state();
            let default = ControllerSettings::default();
            let s = self
                .settings
                .controllers
                .get(&d.info.guid)
                .unwrap_or(&default);
            d.report = XboxReport::from_sdl(state, s.deadzone, &s.left_stick, &s.right_stick);
        }

        if !self.is_enabled(d) || (d.pad.is_none() && !self.start_converting(d)) {
            return;
        }
        if d.sent != Some(d.report) {
            self.submit(d);
        }
        self.hide_if_needed(d);
        refresh_feedback(d, self.settings_for(d).vibration);
    }

    fn update_change(&mut self, d: &mut Device) {
        let (Some(change), Some(open)) = (&mut d.change, &d.open) else {
            return;
        };
        let now = Instant::now();
        if !change.capture.update(&open.raw()) {
            if now >= change.until {
                let label = button_changes::label(&change.target);
                d.change_message = Some(format!(
                    "Tidak ada tombol yang ditekan, jadi {label} tidak diubah."
                ));
                d.change = None;
            }
            return;
        }
        let current = self
            .settings
            .controllers
            .get(&d.info.guid)
            .map(|s| s.buttons.clone())
            .unwrap_or_default();
        match button_changes::assign(&d.base_mapping, &current, &change.target, &change.capture) {
            Ok((changes, message)) => self.set_changes(d, changes, Some(message)),
            Err(message) => {
                change.capture.clear();
                change.until = now + CHANGE_PATIENCE;
                d.change_message = Some(message);
            }
        }
    }

    fn set_changes(&mut self, d: &mut Device, changes: Changes, message: Option<String>) {
        (d.change, d.change_message) = (None, message);
        self.update_settings(d, |s| s.buttons = changes);
        self.apply_layout(d);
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
        d.changes = button_changes::list(&d.base_mapping, &s.buttons);
        d.mapping = button_changes::apply(&d.base_mapping, &s.buttons);
        open.set_layout(&d.mapping);
    }

    fn finish_wizard_if_complete(&mut self, d: &mut Device) {
        let Some(wizard) = d.wizard.take_if(|w| w.step().is_none()) else {
            return;
        };
        if wizard.is_empty() {
            return;
        }
        let mapping = wizard.mapping(&d.info.guid, &d.info.name, &self.platform);
        self.update_settings(d, |s| {
            (s.mapping, s.buttons) = (Some(mapping), Changes::new())
        });
        d.change_message = None;
        self.apply_layout(d);
    }

    fn start_converting(&mut self, d: &mut Device) -> bool {
        if !self.ensure_driver() {
            return false;
        }
        if let Some(parked) = self.parked.remove(&d.key) {
            (d.pad, d.slot) = (Some(parked.pad), parked.slot);
        } else {
            match self.pads.create() {
                Ok(pad) => d.pad = Some(pad),
                Err(e) => {
                    self.driver_failed(e);
                    return false;
                }
            }
        }
        d.sent = None;
        true
    }

    fn stop_converting(&mut self, d: &mut Device) {
        if d.pad.take().is_none() {
            return;
        }
        d.slot = None;
        if d.hidden
            && let (Some(h), Some(id)) = (
                &mut self.hider,
                device_path::instance_id(d.info.path.as_deref()),
            )
        {
            d.hidden = !h.unhide(&id);
        }
    }

    fn release_everything(&mut self) {
        let now = Instant::now();
        for id in self.devices.keys().copied().collect::<Vec<_>>() {
            self.with_device(id, |me, d| {
                me.stop_converting(d);
                if let Some(open) = d.open.take().filter(|_| d.rumble != (0, 0)) {
                    open.rumble(0, 0);
                }
                d.rumble = (0, 0);
                (d.wizard, d.change, d.change_message) = (None, None, None);
                d.report = XboxReport::default();
                (d.next_attempt, d.next_hide) = (now, now);
            });
        }
        self.disconnect_driver();
        self.driver_problem = None;
        (self.next_driver_attempt, self.next_restore) = (now, now);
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
    fn driver_failed(&mut self, message: String) {
        for id in self.devices.keys().copied().collect::<Vec<_>>() {
            self.with_device(id, Self::stop_converting);
        }
        self.disconnect_driver();
        self.driver_problem = Some(message);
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
        if !self.settings.hide_original || d.pad.is_none() || d.hidden || now < d.next_hide {
            return;
        }
        d.next_hide = now + DEVICE_RETRY;
        if let (Some(h), Some(id)) = (
            &mut self.hider,
            device_path::instance_id(d.info.path.as_deref()),
        ) {
            d.hidden = h.hide(&id);
        }
    }

    /// Keeps trying while nothing should be hidden, since another program can be holding `HidHide`.
    fn restore_if_needed(&mut self) {
        if self.settings.active && self.settings.hide_original {
            self.restore_failed = false;
            return;
        }
        let now = Instant::now();
        let Some(h) = self.hider.as_mut().filter(|_| now >= self.next_restore) else {
            return;
        };
        self.next_restore = now + DEVICE_RETRY;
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

        // Our own virtual pads show up as XInput devices too. Until every slot is known, list none of them.
        let own: Vec<Option<u8>> = self
            .devices
            .values()
            .filter(|d| d.pad.is_some())
            .map(|d| d.slot)
            .chain(self.parked.values().map(|p| p.slot))
            .collect();
        let is_own = |d: &Device| {
            let slot = device_path::xinput_slot(d.info.path.as_deref());
            d.is_xinput
                && !own.is_empty()
                && (own.contains(&None) || slot.is_none() || own.contains(&slot))
        };
        let controllers: Vec<_> = self
            .devices
            .values()
            .filter(|d| !is_own(d))
            .map(|d| self.describe(d))
            .collect();

        let hiding = self.settings.active && self.settings.hide_original;
        if hiding
            && now >= self.next_hidhide_check
            && controllers.iter().any(|c| c.status == Status::Converting)
        {
            self.next_hidhide_check = now + HIDHIDE_CHECK;
            self.hidhide_installed = platform::hidhide_installed();
        }
        let hide_problem = self
            .hider
            .as_ref()
            .filter(|_| hiding || self.restore_failed)
            .and_then(DeviceHider::last_error)
            .map(Into::into);

        let mut s = self.output.lock().unwrap_or_else(PoisonError::into_inner);
        *s = Snapshot {
            active: self.settings.active,
            hide_original: self.settings.hide_original,
            converts: platform::CONVERTS,
            driver_problem: self.driver_problem.clone(),
            hide_problem,
            hidhide_installed: self.hidhide_installed,
            crash_guard_problem: platform::crash_guard_problem(),
            autostart: s.autostart,
            theme: self.settings.theme,
            failure: None,
            controllers,
        };
    }

    fn describe(&self, d: &Device) -> ControllerSnapshot {
        let s = self.settings_for(d);
        let open = d.open.as_ref();
        let status = if d.is_xinput {
            Status::AlreadyXInput
        } else if !self.settings.active {
            Status::Paused
        } else if !open.is_some_and(OpenDevice::has_layout) {
            Status::Preparing
        } else if !self.is_enabled(d) {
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
            layout: d.layout,
            slot: if d.is_xinput {
                device_path::xinput_slot(d.info.path.as_deref())
            } else {
                d.slot
            },
            hidden: d.hidden,
            deadzone: s.deadzone,
            vibration: s.vibration,
            report: d.report,
            wizard: d.wizard.as_ref().map(|w| WizardSnapshot {
                index: w.index(),
                message: w.message().map(Into::into),
            }),
            waiting_for: d.change.as_ref().map(|c| c.target.clone()),
            change_message: d.change_message.clone(),
            changes: d.changes.clone(),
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

/// Wheels, flight sticks, vJoy and odd HID devices should not turn into Xbox pads uninvited.
fn looks_like_gamepad(d: &Device) -> bool {
    if (d.info.vendor_id, d.info.product_id) == (0x1234, 0xBEAD) {
        return false; // vJoy
    }
    d.layout == LayoutSource::Known
        || d.open
            .as_ref()
            .is_some_and(|o| o.maybe_gamepad && o.axes >= 2 && o.buttons >= 8)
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
    open.rumble(wanted.0, wanted.1);
}
