//! Everything a virtual controller has that can be driven by the player's gamepad.

use super::capture::Kind;
use super::report::button;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Buttons,
    Shoulders,
    Dpad,
    LeftStick,
    RightStick,
}

#[derive(Debug)]
pub struct Control {
    /// SDL's name. A stick has one control for each direction, so `-lefty` is up on the left stick.
    pub target: &'static str,
    pub kind: Kind,
    pub group: Group,
    /// Its bit in the report; 0 for triggers and stick directions.
    pub bit: u16,
}

const fn new(target: &'static str, group: Group, kind: Kind, bit: u16) -> Control {
    Control {
        target,
        kind,
        group,
        bit,
    }
}

pub const CONTROLS: [Control; 25] = {
    use Group::{Buttons, Dpad, LeftStick, RightStick, Shoulders};
    use Kind::{Button, Stick, Trigger};
    [
        new("a", Buttons, Button, button::A),
        new("b", Buttons, Button, button::B),
        new("x", Buttons, Button, button::X),
        new("y", Buttons, Button, button::Y),
        new("back", Buttons, Button, button::BACK),
        new("start", Buttons, Button, button::START),
        new("guide", Buttons, Button, button::GUIDE),
        new("leftshoulder", Shoulders, Button, button::LEFT_SHOULDER),
        new("rightshoulder", Shoulders, Button, button::RIGHT_SHOULDER),
        new("lefttrigger", Shoulders, Trigger, 0),
        new("righttrigger", Shoulders, Trigger, 0),
        new("dpup", Dpad, Button, button::UP),
        new("dpdown", Dpad, Button, button::DOWN),
        new("dpleft", Dpad, Button, button::LEFT),
        new("dpright", Dpad, Button, button::RIGHT),
        new("-lefty", LeftStick, Stick, 0),
        new("+lefty", LeftStick, Stick, 0),
        new("-leftx", LeftStick, Stick, 0),
        new("+leftx", LeftStick, Stick, 0),
        new("leftstick", LeftStick, Button, button::LEFT_STICK),
        new("-righty", RightStick, Stick, 0),
        new("+righty", RightStick, Stick, 0),
        new("-rightx", RightStick, Stick, 0),
        new("+rightx", RightStick, Stick, 0),
        new("rightstick", RightStick, Button, button::RIGHT_STICK),
    ]
};

#[must_use]
pub fn control(target: &str) -> Option<&'static Control> {
    CONTROLS.iter().find(|c| c.target == target)
}
