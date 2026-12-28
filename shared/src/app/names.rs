//! What controls and inputs are called.

use crate::domain::capture::Kind;
use crate::domain::controls::{Control, Group, control};
use crate::domain::mapping::{Input, owner};
use crate::domain::output::OutputKind;
use crate::domain::problem::Problem;
use crate::engine::{ControllerSnapshot, Family, LayoutSource};
use crate::i18n::{Texts, fill};

/// Its name within its group, such as "Up" on a stick.
pub(super) fn short(t: &Texts, c: &Control, style: OutputKind) -> &'static str {
    let xbox = style == OutputKind::Xbox;
    let pick = |a, b| if xbox { a } else { b };
    match c.target {
        "a" => pick("A", t.cross),
        "b" => pick("B", t.circle),
        "x" => pick("X", t.square),
        "y" => pick("Y", t.triangle),
        "leftshoulder" => pick("LB", "L1"),
        "rightshoulder" => pick("RB", "R1"),
        "lefttrigger" => pick("LT", "L2"),
        "righttrigger" => pick("RT", "R2"),
        "back" => pick("Back", "Share"),
        "start" => pick("Start", "Options"),
        "guide" => pick("Home", "PS"),
        "leftstick" | "rightstick" => t.stick_press,
        "dpup" | "-lefty" | "-righty" => t.up,
        "dpdown" | "+lefty" | "+righty" => t.down,
        "dpleft" | "-leftx" | "-rightx" => t.left,
        _ => t.right,
    }
}

/// Its name on its own, such as "Left stick Up".
pub(super) fn full(t: &Texts, c: &Control, style: OutputKind) -> String {
    let short = short(t, c, style);
    match c.group {
        Group::Buttons | Group::Shoulders => short.into(),
        Group::Dpad => fill(t.part, &[t.dpad, short]),
        Group::LeftStick => fill(t.part, &[t.left_stick, short]),
        Group::RightStick => fill(t.part, &[t.right_stick, short]),
    }
}

pub(super) fn target(t: &Texts, target: &str, style: OutputKind) -> String {
    control(target).map_or_else(String::new, |c| full(t, c, style))
}

pub(super) fn group(t: &Texts, g: Group) -> &'static str {
    match g {
        Group::Buttons => t.buttons,
        Group::Shoulders => t.shoulders,
        Group::Dpad => t.dpad,
        Group::LeftStick => t.left_stick,
        Group::RightStick => t.right_stick,
    }
}

/// The names printed on the gamepad itself, if they are known.
pub(super) fn own_style(family: Family) -> Option<OutputKind> {
    match family {
        Family::Xbox => Some(OutputKind::Xbox),
        Family::PlayStation => Some(OutputKind::PlayStation),
        Family::Other => None,
    }
}

/// An input by its number, and by the name printed on the gamepad if that is certain.
pub(super) fn input(t: &Texts, binding: &str, c: &ControllerSnapshot) -> String {
    let number = |n: usize| (n + 1).to_string();
    let Some(input) = Input::parse(binding) else {
        return t.in_none.into();
    };
    let plain = match input {
        Input::Button(n) => fill(t.in_button, &[&number(n)]),
        Input::Axis(n, 0) => {
            // A trigger uses all of its axis; that is nothing special to point out.
            let is_trigger = owner(binding, &c.automatic).is_some_and(|o| o.kind == Kind::Trigger);
            let template = if is_trigger {
                t.in_axis
            } else {
                t.in_axis_full
            };
            fill(template, &[&number(n)])
        }
        Input::Axis(n, half) => {
            let axis = fill(t.in_axis, &[&number(n)]);
            format!("{axis} {}", if half > 0 { "+" } else { "−" })
        }
        Input::Hat(n, direction) => {
            let direction = match direction {
                1 => t.up,
                2 => t.right,
                4 => t.down,
                _ => t.left,
            };
            let text = fill(t.in_hat, &[&number(n), direction]);
            // Its name says it all.
            return text;
        }
    };
    let printed = own_style(c.facts.family)
        .filter(|_| c.layout == LayoutSource::Known)
        .zip(owner(binding, &c.automatic));
    match printed {
        Some((style, o)) => fill(t.in_known, &[&plain, &full(t, o, style)]),
        None => plain,
    }
}

pub(super) fn problem(t: &Texts, p: &Problem) -> String {
    match p {
        Problem::NoVirtualPadDriver => t.p_no_driver.into(),
        Problem::OldVirtualPadDriver => t.p_old_driver.into(),
        Problem::SilentVirtualPadDriver => t.p_silent_driver.into(),
        Problem::VirtualPadFailed(why) => fill(t.p_driver_failed, &[why]),
        Problem::HidHideBusy => t.p_hidhide_busy.into(),
        Problem::HidHideFailed(why) => fill(t.p_hidhide_failed, &[why]),
        Problem::UnknownProgramPath => t.p_no_path.into(),
        Problem::NoOjd => t.p_no_ojd.into(),
        Problem::OldOjd => t.p_old_ojd.into(),
        Problem::OjdNotRunning => t.p_ojd_starting.into(),
        Problem::InUse => t.p_in_use.into(),
        Problem::Other(text) => text.clone(),
    }
}
