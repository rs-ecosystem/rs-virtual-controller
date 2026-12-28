//! The Customize page: what drives each control, and how the sticks react.

use facet::Facet;
use serde::{Deserialize, Serialize};

use super::names;
use super::view::percent;
use crate::domain::capture::Kind;
use crate::domain::controls::{CONTROLS, Control, Group, control};
use crate::domain::mapping::{Input, Note};
use crate::domain::report::PadReport;
use crate::domain::settings::StickSettings;
use crate::engine::{ControllerSnapshot, LayoutSource};
use crate::i18n::{Texts, fill};

/// This far, a trigger or stick counts as used.
const TRIGGER_USED: u8 = 40;
const STICK_USED: i16 = 12000;

/// One control of the virtual controller and the input that drives it.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // four independent things to show
pub struct MappingRow {
    pub target: String,
    pub name: String,
    pub full_name: String,
    pub input: String,
    pub has_input: bool,
    /// Differs from the automatic layout, so it can be reset.
    pub changed: bool,
    /// Takes the next input pressed.
    pub waiting: bool,
    /// Being used right now.
    pub active: bool,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MappingGroup {
    pub title: String,
    pub rows: Vec<MappingRow>,
}

/// An input of the gamepad that can be chosen without pressing it.
#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct InputChoice {
    pub binding: String,
    pub label: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StickView {
    pub sensitivity_percent: u32,
    pub invert_horizontal: bool,
    pub invert_vertical: bool,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CustomizeView {
    pub prompt: String,
    /// Empty when there is nothing to say.
    pub message: String,
    /// The control waiting for a press, or empty.
    pub waiting_for: String,
    pub groups: Vec<MappingGroup>,
    pub inputs: Vec<InputChoice>,
    pub left: StickView,
    pub right: StickView,
    pub can_reset: bool,
}

pub(super) fn view(t: &Texts, c: &ControllerSnapshot) -> CustomizeView {
    let stick = |s: &StickSettings| StickView {
        sensitivity_percent: percent(s.sensitivity),
        invert_horizontal: s.invert_x,
        invert_vertical: s.invert_y,
    };
    let groups = [
        Group::Buttons,
        Group::Shoulders,
        Group::Dpad,
        Group::LeftStick,
        Group::RightStick,
    ];
    let plain = StickSettings::default();
    let waiting = c.waiting_for.as_deref().and_then(control);
    CustomizeView {
        prompt: match waiting {
            Some(w) => {
                let template = match w.kind {
                    Kind::Button => t.press_for,
                    Kind::Trigger => t.pull_for,
                    Kind::Stick => t.push_for,
                };
                fill(template, &[&names::full(t, w, c.output)])
            }
            None => t.pick.into(),
        },
        message: c.note.as_ref().map_or_else(String::new, |n| note(t, n, c)),
        waiting_for: c.waiting_for.clone().unwrap_or_default(),
        groups: groups
            .into_iter()
            .map(|g| MappingGroup {
                title: names::group(t, g).into(),
                rows: CONTROLS
                    .iter()
                    .filter(|x| x.group == g)
                    .map(|x| row(t, x, c))
                    .collect(),
            })
            .collect(),
        inputs: inputs(t, c),
        left: stick(&c.left_stick),
        right: stick(&c.right_stick),
        can_reset: c.bindings != c.automatic
            || c.layout == LayoutSource::Custom
            || c.left_stick != plain
            || c.right_stick != plain,
    }
}

fn row(t: &Texts, x: &Control, c: &ControllerSnapshot) -> MappingRow {
    let binding = c.bindings.get(x.target).map_or("", String::as_str);
    let waiting = c.waiting_for.as_deref() == Some(x.target);
    MappingRow {
        target: x.target.into(),
        name: names::short(t, x, c.output).into(),
        full_name: names::full(t, x, c.output),
        input: if waiting {
            t.press_now.into()
        } else {
            names::input(t, binding, c)
        },
        has_input: !binding.is_empty(),
        changed: c.automatic.get(x.target).map(String::as_str) != Some(binding),
        waiting,
        active: is_used(x, &c.report),
    }
}

fn is_used(x: &Control, r: &PadReport) -> bool {
    match x.target {
        "lefttrigger" => r.left_trigger >= TRIGGER_USED,
        "righttrigger" => r.right_trigger >= TRIGGER_USED,
        "-lefty" => r.left_y >= STICK_USED,
        "+lefty" => r.left_y <= -STICK_USED,
        "-leftx" => r.left_x <= -STICK_USED,
        "+leftx" => r.left_x >= STICK_USED,
        "-righty" => r.right_y >= STICK_USED,
        "+righty" => r.right_y <= -STICK_USED,
        "-rightx" => r.right_x <= -STICK_USED,
        "+rightx" => r.right_x >= STICK_USED,
        _ => r.buttons & x.bit != 0,
    }
}

fn inputs(t: &Texts, c: &ControllerSnapshot) -> Vec<InputChoice> {
    let buttons = (0..c.buttons).map(Input::Button);
    let hats = (0..c.hats).flat_map(|n| [1, 4, 8, 2].map(|direction| Input::Hat(n, direction)));
    let axes = (0..c.axes).flat_map(|n| [-1, 1, 0].map(|half| Input::Axis(n, half)));
    buttons
        .chain(hats)
        .chain(axes)
        .map(|i| InputChoice {
            label: names::input(t, &i.binding(), c),
            binding: i.binding(),
        })
        .collect()
}

fn note(t: &Texts, n: &Note, c: &ControllerSnapshot) -> String {
    let name = |target: &str| names::target(t, target, c.output);
    match n {
        Note::Swapped { target, with } => fill(t.n_swapped, &[&name(target), &name(with)]),
        Note::Uses {
            target,
            binding,
            lost,
        } => {
            let uses = if binding.is_empty() {
                fill(t.n_cleared, &[&name(target)])
            } else {
                fill(t.n_uses, &[&name(target), &names::input(t, binding, c)])
            };
            if lost.is_empty() {
                return uses;
            }
            let lost: Vec<String> = lost.iter().map(|l| name(l)).collect();
            fill(t.n_lost, &[&uses, &lost.join(t.list_join)])
        }
        Note::NothingPressed { target } => fill(t.n_nothing, &[&name(target)]),
        Note::Unclear => t.n_unclear.into(),
        Note::ThatIsAStick => t.n_stick.into(),
    }
}
