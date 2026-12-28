//! What the shell shows, in the player's language.

use facet::Facet;
use serde::{Deserialize, Serialize};

use super::credits::{self, CreditsView};
use super::customize::{self, CustomizeView};
use super::testing::{self, TestView};
use super::{Appearance, LanguageChoice, Model, OutputChoice, Tab, names};
use crate::domain::connection::Connection;
use crate::domain::output::OutputKind;
use crate::domain::problem::Problem;
use crate::domain::settings::{Language, Theme};
use crate::engine::{ControllerSnapshot, LayoutSource, Snapshot, Status};
use crate::i18n::{Labels, Texts, fill, labels, texts};

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub enum Tone {
    #[default]
    Muted,
    /// Connected and fine.
    Success,
    /// Working through a virtual controller.
    Info,
    Warning,
    Error,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum NoticeAction {
    None,
    InstallVirtualPad,
    InstallHidHide,
    InstallHelper,
    TurnOn,
    /// Starts the app again. Done by the shell.
    Restart,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct NoticeView {
    pub tone: Tone,
    pub title: String,
    pub text: String,
    pub action: NoticeAction,
    pub action_label: String,
}

/// The controller picture, exactly as games see it. Triggers 0..255, sticks -32767..32767, up positive.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PadView {
    /// `XInput` button bits.
    pub buttons: u32,
    pub left_trigger: u32,
    pub right_trigger: u32,
    pub left_x: i32,
    pub left_y: i32,
    pub right_x: i32,
    pub right_y: i32,
}

/// One fact about the gamepad. Only what it tells is listed.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DetailRow {
    pub label: String,
    pub value: String,
}

/// What the lower part of the detail page shows.
#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum DetailMode {
    /// Nothing can be read from the gamepad right now.
    Compact,
    Live,
    Customize,
    Test,
}

/// One connected gamepad in the sidebar.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct GamepadRow {
    pub key: String,
    pub name: String,
    pub connection: String,
    /// Empty if the gamepad has none.
    pub serial: String,
    pub status: String,
    pub tone: Tone,
    /// What is wrong, worst first. Empty if all is well.
    pub trouble: Vec<NoticeView>,
    pub selected: bool,
}

/// The selected gamepad.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct GamepadView {
    pub key: String,
    pub name: String,
    /// Connection and battery.
    pub about: String,
    /// The player badge, or empty.
    pub player: String,
    pub notices: Vec<NoticeView>,
    pub can_activate: bool,
    pub activated: bool,
    pub activation: String,
    pub mode: DetailMode,
    /// Empty unless the layout is a guess the player should check.
    pub guess_notice: String,
    pub pad: PadView,
    /// What games see this gamepad as; the picture and button names follow it.
    pub output: OutputChoice,
    pub output_detail: String,
    pub deadzone_percent: u32,
    pub vibration: bool,
    pub details: Vec<DetailRow>,
    pub customize: Option<CustomizeView>,
    pub test: Option<TestView>,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewModel {
    pub tab: Tab,
    pub appearance: Appearance,
    pub language: LanguageChoice,
    /// The fixed words of the shell.
    pub labels: Labels,
    pub version: String,
    pub active: bool,
    pub tray_text: String,
    /// About the app as a whole rather than one gamepad.
    pub notices: Vec<NoticeView>,
    pub gamepads_title: String,
    pub gamepads: Vec<GamepadRow>,
    pub gamepad: Option<GamepadView>,
    /// Both empty when a gamepad is shown.
    pub empty_title: String,
    pub empty_text: String,
    /// Options that macOS has no need for.
    pub show_windows_options: bool,
    pub autostart: bool,
    pub can_uninstall: bool,
    pub hide_original: bool,
    pub helper_ready: bool,
    /// The app should start itself again now. Nothing the player is doing gets lost.
    pub restart: bool,
    pub copy_report_label: String,
    /// Present on its page.
    pub credits: Option<CreditsView>,
}

const LOW_BATTERY: u8 = 15;

pub(super) fn view(model: &Model) -> ViewModel {
    let s = &model.snapshot;
    let t = texts(s.language);
    // The one the player chose, or the first while that one is away.
    let selected = s
        .controllers
        .iter()
        .find(|c| model.selected.as_ref() == Some(&c.key))
        .or(s.controllers.first());
    let (empty_title, empty_text) = if selected.is_some() || s.failure.is_some() {
        ("", "")
    } else if !model.ready {
        (t.starting, t.starting_text)
    } else {
        (t.connect, t.connect_text)
    };
    let converting = s
        .controllers
        .iter()
        .filter(|c| c.status == Status::Converting)
        .count();
    ViewModel {
        tab: model.tab,
        appearance: match s.theme {
            Theme::System => Appearance::System,
            Theme::Light => Appearance::Light,
            Theme::Dark => Appearance::Dark,
        },
        language: match s.language {
            Language::English => LanguageChoice::English,
            Language::Indonesian => LanguageChoice::Indonesian,
            Language::Chinese => LanguageChoice::Chinese,
            Language::Japanese => LanguageChoice::Japanese,
        },
        labels: words(t, s),
        version: fill(t.version, &[env!("CARGO_PKG_VERSION")]),
        active: s.active,
        tray_text: match converting {
            _ if !s.active => t.tray_off.into(),
            0 => t.tray_none.into(),
            n => fill(t.tray_count, &[&n.to_string()]),
        },
        notices: if model.ready {
            app_notices(t, s)
        } else {
            Vec::new()
        },
        gamepads_title: match s.controllers.len() {
            0 => t.gamepads.into(),
            n => fill(t.gamepads_count, &[&n.to_string()]),
        },
        gamepads: s
            .controllers
            .iter()
            .map(|c| row(t, c, s, selected.is_some_and(|x| x.key == c.key)))
            .collect(),
        gamepad: selected.map(|c| detail(t, c, s, model)),
        empty_title: empty_title.into(),
        empty_text: empty_text.into(),
        show_windows_options: s.windows,
        autostart: s.autostart,
        can_uninstall: s.can_uninstall,
        hide_original: s.hide_original,
        helper_ready: s.helper_ready,
        restart: s.restart_needed
            && !s
                .controllers
                .iter()
                .any(|c| c.waiting_for.is_some() || c.test.is_some()),
        copy_report_label: if model.copied {
            t.copied
        } else {
            t.copy_report
        }
        .into(),
        credits: (model.tab == Tab::Licences).then(|| credits::view(s.windows)),
    }
}

fn words(t: &Texts, s: &Snapshot) -> Labels {
    let mut words = labels(s.language);
    if !s.windows {
        words.autostart = t.autostart_mac.into();
        words.autostart_detail = t.autostart_detail_mac.into();
        words.hide_original_detail = t.hide_original_detail_mac.into();
    }
    words
}

fn notice(tone: Tone, title: impl Into<String>, text: impl Into<String>) -> NoticeView {
    NoticeView {
        tone,
        title: title.into(),
        text: text.into(),
        action: NoticeAction::None,
        action_label: String::new(),
    }
}

impl NoticeView {
    fn with(self, action: NoticeAction, label: &str) -> Self {
        Self {
            action,
            action_label: label.into(),
            ..self
        }
    }
}

fn app_notices(t: &Texts, s: &Snapshot) -> Vec<NoticeView> {
    let mut all = Vec::new();
    if let Some(failure) = &s.failure {
        let text = fill(t.failure_text, &[failure]);
        all.push(notice(Tone::Error, t.failure, text));
    }
    if s.restart_needed {
        all.push(
            notice(Tone::Warning, t.restart, t.restart_text)
                .with(NoticeAction::Restart, t.restart_action),
        );
    }
    if let Some(problem) = s
        .hide_problem
        .as_ref()
        .filter(|_| !(s.active && s.hide_original))
    {
        let text = fill(t.retrying, &[&names::problem(t, problem)]);
        all.push(notice(Tone::Warning, t.still_hidden, text));
    }
    all
}

/// Everything worth telling about one gamepad, worst first.
fn gamepad_notices(t: &Texts, c: &ControllerSnapshot, s: &Snapshot) -> Vec<NoticeView> {
    let mut all = Vec::new();
    let converting = c.status == Status::Converting;
    if c.blocked {
        all.push(notice(Tone::Error, t.blocked, t.blocked_text));
    }
    if c.status == Status::WaitingForDriver {
        let problem = s.driver_problem.as_ref();
        let text = problem.map_or_else(String::new, |p| names::problem(t, p));
        let label = if s.windows {
            t.install_driver
        } else {
            t.get_ojd
        };
        all.push(match problem {
            // It gets better by itself.
            Some(Problem::OjdNotRunning) => notice(Tone::Warning, t.no_virtual, text),
            _ => {
                notice(Tone::Error, t.no_virtual, text).with(NoticeAction::InstallVirtualPad, label)
            }
        });
    }
    if !c.convertible {
        all.push(notice(Tone::Warning, t.unmatched, t.unmatched_text));
    }
    let readable = c.axes + c.buttons > 0;
    if readable && (c.axes < 2 || c.buttons < 4) {
        let counts = [c.buttons.to_string(), c.axes.to_string()];
        let text = fill(t.partly_read_text, &[&counts[0], &counts[1]]);
        all.push(notice(Tone::Warning, t.partly_read, text));
    }
    if converting && s.hide_original {
        if let Some(problem) = &s.hide_problem {
            let text = fill(t.not_hidden_text, &[&names::problem(t, problem)]);
            all.push(notice(Tone::Warning, t.not_hidden, text));
        } else if s.windows && !s.hidhide_installed {
            all.push(
                notice(Tone::Warning, t.double, t.double_text)
                    .with(NoticeAction::InstallHidHide, t.install_hidhide),
            );
        }
    }
    if let Some(slot) = c.slot.filter(|_| c.behind_original) {
        let title = fill(t.behind, &[&(slot + 1).to_string()]);
        all.push(notice(Tone::Warning, title, t.behind_text));
    }
    if let Some(b) = c
        .battery
        .filter(|b| b.percent <= LOW_BATTERY && !b.charging)
    {
        let title = fill(t.low_battery, &[&b.percent.to_string()]);
        all.push(notice(Tone::Warning, title, t.low_battery_text));
    }
    let hides = s.windows && s.hide_original && s.hidhide_installed && !s.restart_needed;
    if converting && hides && !s.helper_ready {
        all.push(
            notice(Tone::Muted, t.helper, t.helper_text).with(NoticeAction::InstallHelper, t.allow),
        );
    }
    if c.activated && !s.active {
        all.push(
            notice(Tone::Muted, t.switched_off, t.switched_off_text)
                .with(NoticeAction::TurnOn, t.turn_on),
        );
    }
    all
}

fn is_trouble(n: &NoticeView) -> bool {
    matches!(n.tone, Tone::Warning | Tone::Error)
}

fn connection(t: &Texts, c: &ControllerSnapshot) -> &'static str {
    match c.connection {
        Connection::Usb => t.usb,
        Connection::Bluetooth => t.bluetooth,
        Connection::Receiver => t.receiver,
        // The status already says that it is connected.
        Connection::Unknown => "",
    }
}

fn row(t: &Texts, c: &ControllerSnapshot, s: &Snapshot, selected: bool) -> GamepadRow {
    let trouble: Vec<_> = gamepad_notices(t, c, s)
        .into_iter()
        .filter(is_trouble)
        .collect();
    let (status, tone) = match c.status {
        _ if c.blocked => (t.unreadable, Tone::Error),
        Status::WaitingForDriver => (t.virtual_failed, Tone::Error),
        Status::Converting => (t.virtual_on, Tone::Info),
        Status::Replugging => (t.reconnecting, Tone::Muted),
        Status::Preparing => (t.preparing, Tone::Muted),
        Status::Off | Status::Paused => (t.connected, Tone::Success),
    };
    GamepadRow {
        key: c.key.clone(),
        name: c.name.clone(),
        connection: connection(t, c).into(),
        serial: c
            .serial
            .as_ref()
            .map_or_else(String::new, |n| fill(t.serial_short, &[n])),
        status: status.into(),
        // The colour warns; the words still say whether the virtual controller runs.
        tone: trouble.first().map_or(tone, |worst| worst.tone),
        trouble,
        selected,
    }
}

fn detail(t: &Texts, c: &ControllerSnapshot, s: &Snapshot, model: &Model) -> GamepadView {
    let (output, output_detail, seen_as) = match c.output {
        OutputKind::Xbox => (
            OutputChoice::Xbox,
            if s.windows {
                t.xbox_detail
            } else {
                t.xbox_detail_mac
            },
            t.an_xbox,
        ),
        OutputKind::PlayStation => (
            OutputChoice::PlayStation,
            if s.windows {
                t.playstation_detail
            } else {
                t.playstation_detail_mac
            },
            t.a_playstation,
        ),
    };
    let readable = matches!(
        c.status,
        Status::Converting | Status::WaitingForDriver | Status::Off
    ) && c.axes + c.buttons > 0;
    let is_open = |page: &Option<String>| page.as_deref() == Some(&c.key);
    let mode = if !readable {
        DetailMode::Compact
    } else if is_open(&model.testing) {
        DetailMode::Test
    } else if is_open(&model.customizing) {
        DetailMode::Customize
    } else {
        DetailMode::Live
    };
    let guess = match (c.layout, mode) {
        (LayoutSource::Guessed, DetailMode::Live) => t.guess,
        (LayoutSource::Guessed, DetailMode::Customize) => t.guess_here,
        _ => "",
    };
    let r = &c.report;
    let battery = c
        .battery
        .map(|b| fill(t.battery_short, &[&b.percent.to_string()]));
    let charging = c.battery.filter(|b| b.charging).map(|_| t.charging);
    let about: Vec<&str> = [Some(connection(t, c)), battery.as_deref(), charging]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    GamepadView {
        key: c.key.clone(),
        name: c.name.clone(),
        about: about.join(" · "),
        player: c
            .slot
            .filter(|_| c.status == Status::Converting)
            .map(|slot| fill(t.player, &[&(slot + 1).to_string()]))
            .unwrap_or_default(),
        notices: gamepad_notices(t, c, s),
        can_activate: c.convertible,
        activated: c.activated,
        activation: match c.status {
            Status::Converting => fill(t.activation_on, &[seen_as]),
            Status::WaitingForDriver => t.activation_failed.into(),
            Status::Replugging => t.activation_replug.into(),
            _ if c.activated => t.activation_wait.into(),
            _ => t.activation_off.into(),
        },
        mode,
        guess_notice: guess.into(),
        pad: PadView {
            buttons: r.buttons.into(),
            left_trigger: r.left_trigger.into(),
            right_trigger: r.right_trigger.into(),
            left_x: r.left_x.into(),
            left_y: r.left_y.into(),
            right_x: r.right_x.into(),
            right_y: r.right_y.into(),
        },
        output,
        output_detail: output_detail.into(),
        deadzone_percent: percent(c.deadzone),
        vibration: c.vibration,
        details: details(t, c, s),
        customize: (mode == DetailMode::Customize).then(|| customize::view(t, c)),
        test: c
            .test
            .as_ref()
            .filter(|_| mode == DetailMode::Test)
            .map(|x| testing::view(t, c, x)),
    }
}

/// What this gamepad tells about itself. What it does not tell is left out.
fn details(t: &Texts, c: &ControllerSnapshot, s: &Snapshot) -> Vec<DetailRow> {
    let f = &c.facts;
    let joined = |parts: Vec<Option<&str>>| {
        let parts: Vec<&str> = parts.into_iter().flatten().collect();
        (!parts.is_empty()).then(|| parts.join(t.list_join))
    };
    let known = c.axes + c.buttons > 0;
    let counts = [c.buttons, c.axes, c.hats].map(|n| n.to_string());
    let fingers: u32 = f.touchpads.iter().map(|n| u32::from(*n)).sum();
    let layout = match c.layout {
        LayoutSource::Known => t.layout_known,
        LayoutSource::Custom => t.layout_custom,
        LayoutSource::Guessed => t.layout_guess,
    };
    let rows = [
        (t.d_model, (!f.model.is_empty()).then(|| f.model.clone())),
        (
            t.d_connection,
            (c.connection != Connection::Unknown).then(|| connection(t, c).into()),
        ),
        (t.d_battery, c.battery.map(|b| format!("{}%", b.percent))),
        (
            t.d_charging,
            c.battery.map(|b| {
                if b.charging {
                    t.charging
                } else {
                    t.discharging
                }
                .into()
            }),
        ),
        (
            t.d_read,
            s.windows
                .then(|| if c.xinput { "X-Input" } else { "D-Input / HID" }.into()),
        ),
        (
            t.d_inputs,
            known.then(|| fill(t.inputs, &[&counts[0], &counts[1], &counts[2]])),
        ),
        (
            t.d_layout,
            known.then(|| {
                if c.bindings == c.automatic {
                    layout.into()
                } else {
                    fill(t.layout_changed, &[layout])
                }
            }),
        ),
        (
            t.d_motion,
            joined(vec![
                f.gyroscope.then_some(t.gyroscope),
                f.accelerometer.then_some(t.accelerometer),
            ]),
        ),
        (
            t.d_touchpad,
            (fingers > 0).then(|| fill(t.touch_points, &[&fingers.to_string()])),
        ),
        (
            t.d_vibration,
            f.rumble.then(|| {
                if f.trigger_rumble {
                    t.vibration_triggers
                } else {
                    t.vibration_yes
                }
                .into()
            }),
        ),
        (t.d_light, f.light.then(|| t.light_yes.into())),
        (
            t.d_visible,
            Some(
                match (c.hidden, s.windows) {
                    (false, _) => t.visible_yes,
                    (true, true) => t.visible_hidden,
                    (true, false) => t.visible_silent,
                }
                .into(),
            ),
        ),
        (t.d_serial, c.serial.clone()),
        (
            t.d_id,
            (c.vendor_id != 0).then(|| format!("{:04X}:{:04X}", c.vendor_id, c.product_id)),
        ),
        (
            t.d_firmware,
            (f.firmware != 0).then(|| format!("{:X}", f.firmware)),
        ),
    ];
    rows.into_iter()
        .filter_map(|(label, value)| {
            Some(DetailRow {
                label: label.into(),
                value: value?,
            })
        })
        .collect()
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped first
pub(super) fn percent(v: f64) -> u32 {
    (v * 100.0).round().clamp(0.0, 1000.0) as u32
}
