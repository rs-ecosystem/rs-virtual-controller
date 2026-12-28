//! The few SDL calls the engine needs, wrapped so the rest of it is safe code.

use std::ffi::{CStr, CString, c_char, c_int};

use sdl3_sys::events::*;
use sdl3_sys::gamepad::*;
use sdl3_sys::guid::SDL_GUIDToString;
use sdl3_sys::hints::SDL_SetHint;
use sdl3_sys::init::{SDL_INIT_GAMEPAD, SDL_Init, SDL_Quit};
use sdl3_sys::joystick::*;
use sdl3_sys::main::SDL_SetMainReady;
use sdl3_sys::platform::SDL_GetPlatform;
use sdl3_sys::power::{SDL_POWERSTATE_CHARGED, SDL_POWERSTATE_CHARGING, SDL_POWERSTATE_ON_BATTERY};
use sdl3_sys::properties::SDL_GetBooleanProperty;
use sdl3_sys::sensor::{SDL_SENSOR_ACCEL, SDL_SENSOR_GYRO, SDL_SensorType};
use sdl3_sys::stdinc::SDL_free;
use sdl3_sys::timer::SDL_GetTicksNS;

use crate::domain::capture::RawState;
use crate::domain::report::{SdlState, button};
use crate::engine::identity::DeviceInfo;
use crate::engine::{Battery, Extra, Facts, Family};

pub type Id = u32;

fn text(p: *const c_char) -> Option<String> {
    // SAFETY: SDL returns either null or a null-terminated string that is copied right away.
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

pub enum DeviceEvent {
    Added(Id),
    Removed(Id),
    /// Something changed on the controller, at this time in nanoseconds.
    Input(Id, u64),
    Turning(Id, [f32; 3], u64),
    Acceleration(Id, [f32; 3], u64),
}

/// The buttons SDL knows that no virtual controller has.
const EXTRAS: [(SDL_GamepadButton, Extra); 11] = [
    (SDL_GAMEPAD_BUTTON_TOUCHPAD, Extra::Touchpad),
    (SDL_GAMEPAD_BUTTON_RIGHT_PADDLE1, Extra::Paddle(1)),
    (SDL_GAMEPAD_BUTTON_LEFT_PADDLE1, Extra::Paddle(2)),
    (SDL_GAMEPAD_BUTTON_RIGHT_PADDLE2, Extra::Paddle(3)),
    (SDL_GAMEPAD_BUTTON_LEFT_PADDLE2, Extra::Paddle(4)),
    (SDL_GAMEPAD_BUTTON_MISC1, Extra::Other(1)),
    (SDL_GAMEPAD_BUTTON_MISC2, Extra::Other(2)),
    (SDL_GAMEPAD_BUTTON_MISC3, Extra::Other(3)),
    (SDL_GAMEPAD_BUTTON_MISC4, Extra::Other(4)),
    (SDL_GAMEPAD_BUTTON_MISC5, Extra::Other(5)),
    (SDL_GAMEPAD_BUTTON_MISC6, Extra::Other(6)),
];

const BUTTONS: [(SDL_GamepadButton, u16); 15] = [
    (SDL_GAMEPAD_BUTTON_SOUTH, button::A),
    (SDL_GAMEPAD_BUTTON_EAST, button::B),
    (SDL_GAMEPAD_BUTTON_WEST, button::X),
    (SDL_GAMEPAD_BUTTON_NORTH, button::Y),
    (SDL_GAMEPAD_BUTTON_BACK, button::BACK),
    (SDL_GAMEPAD_BUTTON_GUIDE, button::GUIDE),
    (SDL_GAMEPAD_BUTTON_START, button::START),
    (SDL_GAMEPAD_BUTTON_LEFT_STICK, button::LEFT_STICK),
    (SDL_GAMEPAD_BUTTON_RIGHT_STICK, button::RIGHT_STICK),
    (SDL_GAMEPAD_BUTTON_LEFT_SHOULDER, button::LEFT_SHOULDER),
    (SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER, button::RIGHT_SHOULDER),
    (SDL_GAMEPAD_BUTTON_DPAD_UP, button::UP),
    (SDL_GAMEPAD_BUTTON_DPAD_DOWN, button::DOWN),
    (SDL_GAMEPAD_BUTTON_DPAD_LEFT, button::LEFT),
    (SDL_GAMEPAD_BUTTON_DPAD_RIGHT, button::RIGHT),
];

/// Now, on the clock of the events.
pub fn time() -> u64 {
    // SAFETY: only reads a clock.
    unsafe { SDL_GetTicksNS() }
}

/// SDL is started once and used from one thread.
pub struct Sdl {
    pub platform: String,
}

impl Sdl {
    pub fn start(database: &str) -> Result<Self, String> {
        for (name, value) in [
            // Games are in the foreground while this app works, so background input is essential.
            (c"SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", c"1"),
            (c"SDL_JOYSTICK_THREAD", c"1"),
            // These backends hide the device path, which is needed to tell XInput devices apart and to hide originals.
            (c"SDL_JOYSTICK_WGI", c"0"),
            (c"SDL_JOYSTICK_GAMEINPUT", c"0"),
            (c"SDL_JOYSTICK_RAWINPUT", c"0"),
            // The same on macOS, where it could not be opened exclusively either.
            (c"SDL_JOYSTICK_MFI", c"0"),
            (c"SDL_NO_SIGNAL_HANDLERS", c"1"),
        ] {
            // SAFETY: both strings are null-terminated constants.
            unsafe { SDL_SetHint(name.as_ptr(), value.as_ptr()) };
        }
        // SAFETY: called once, before any other SDL call on this thread.
        unsafe {
            SDL_SetMainReady();
            if !SDL_Init(SDL_INIT_GAMEPAD) {
                let error = text(sdl3_sys::error::SDL_GetError()).unwrap_or_default();
                return Err(format!("SDL did not start: {error}"));
            }
        }
        // SAFETY: returns a constant string.
        let platform = text(unsafe { SDL_GetPlatform() }).unwrap_or_default();
        let ours = format!("platform:{platform},");
        for line in database
            .lines()
            .filter(|l| !l.starts_with('#') && l.contains(&ours))
        {
            // SAFETY: SDL copies the string.
            unsafe { SDL_AddGamepadMapping(c(line).as_ptr()) };
        }
        Ok(Self { platform })
    }

    /// Sleeps until something happens, at most 10 ms. What controllers send is only told with
    /// `testing`; everything else reads their state instead.
    #[allow(clippy::unused_self)] // needs SDL running
    pub fn events(&self, testing: bool) -> Vec<DeviceEvent> {
        let mut found = Vec::new();
        let mut e = SDL_Event::default();
        // SAFETY: `e` is a valid event that SDL fills; the union field matches the type checked first.
        unsafe {
            let mut more = SDL_WaitEventTimeout(&raw mut e, 10);
            while more {
                if e.r#type == u32::from(SDL_EVENT_JOYSTICK_ADDED) {
                    found.push(DeviceEvent::Added(e.jdevice.which.0));
                } else if e.r#type == u32::from(SDL_EVENT_JOYSTICK_REMOVED) {
                    found.push(DeviceEvent::Removed(e.jdevice.which.0));
                } else if testing {
                    found.extend(sent(&e));
                }
                more = SDL_PollEvent(&raw mut e);
            }
        }
        found
    }
}

/// # Safety
/// The event must have come from SDL.
unsafe fn sent(e: &SDL_Event) -> Option<DeviceEvent> {
    // SAFETY: every event has a type, and the union field matches the type checked first.
    unsafe {
        let kind = SDL_EventType(e.r#type);
        if kind == SDL_EVENT_JOYSTICK_AXIS_MOTION {
            Some(DeviceEvent::Input(e.jaxis.which.0, e.jaxis.timestamp))
        } else if kind == SDL_EVENT_JOYSTICK_BUTTON_DOWN || kind == SDL_EVENT_JOYSTICK_BUTTON_UP {
            Some(DeviceEvent::Input(e.jbutton.which.0, e.jbutton.timestamp))
        } else if kind == SDL_EVENT_JOYSTICK_HAT_MOTION {
            Some(DeviceEvent::Input(e.jhat.which.0, e.jhat.timestamp))
        } else if kind == SDL_EVENT_GAMEPAD_SENSOR_UPDATE {
            let s = &e.gsensor;
            let event = match SDL_SensorType(s.sensor) {
                SDL_SENSOR_GYRO => DeviceEvent::Turning,
                SDL_SENSOR_ACCEL => DeviceEvent::Acceleration,
                _ => return None,
            };
            Some(event(s.which.0, s.data, s.timestamp))
        } else {
            None
        }
    }
}

impl Drop for Sdl {
    fn drop(&mut self) {
        // SAFETY: every controller has been closed by its owner before SDL is dropped.
        unsafe { SDL_Quit() };
    }
}

pub fn info(id: Id) -> DeviceInfo {
    let id = SDL_JoystickID(id);
    let mut guid = [0 as c_char; 33];
    // SAFETY: plain queries; the GUID buffer has the 33 bytes SDL asks for.
    unsafe {
        SDL_GUIDToString(SDL_GetJoystickGUIDForID(id), guid.as_mut_ptr(), 33);
        let path = text(SDL_GetJoystickPathForID(id));
        let (vendor_id, product_id) = (
            SDL_GetJoystickVendorForID(id),
            SDL_GetJoystickProductForID(id),
        );
        DeviceInfo {
            name: text(SDL_GetJoystickNameForID(id)).unwrap_or_else(|| "Controller".into()),
            guid: text(guid.as_ptr()).unwrap_or_default(),
            #[cfg(target_os = "macos")]
            path: crate::platform::path_of(path, vendor_id, product_id),
            #[cfg(windows)]
            path,
            vendor_id,
            product_id,
        }
    }
}

/// The layout SDL already knows for this model.
pub fn known_mapping(id: Id) -> Option<String> {
    let id = SDL_JoystickID(id);
    // SAFETY: the returned string belongs to us and is freed after copying.
    unsafe {
        if !SDL_IsGamepad(id) {
            return None;
        }
        let p = SDL_GetGamepadMappingForID(id);
        let mapping = text(p);
        SDL_free(p.cast());
        mapping
    }
}

/// An open controller, closed when dropped.
pub struct OpenDevice {
    id: Id,
    joystick: *mut SDL_Joystick,
    gamepad: *mut SDL_Gamepad,
    pub axes: usize,
    pub buttons: usize,
    pub hats: usize,
}

impl OpenDevice {
    /// Fails while another program holds the controller.
    pub fn open(id: Id) -> Option<Self> {
        let count = |n: c_int| usize::try_from(n).unwrap_or(0);
        // SAFETY: the pointer is checked before use.
        unsafe {
            let joystick = SDL_OpenJoystick(SDL_JoystickID(id));
            if joystick.is_null() {
                return None;
            }
            Some(Self {
                id,
                joystick,
                gamepad: std::ptr::null_mut(),
                axes: count(SDL_GetNumJoystickAxes(joystick)),
                buttons: count(SDL_GetNumJoystickButtons(joystick)),
                hats: count(SDL_GetNumJoystickHats(joystick)),
            })
        }
    }

    /// Many controllers have none, and some give one that only looks like it.
    pub fn serial(&self) -> Option<String> {
        // SAFETY: the joystick is open.
        let serial = text(unsafe { SDL_GetJoystickSerial(self.joystick) })?;
        let serial = serial.trim();
        let real = serial
            .chars()
            .any(|c| c.is_ascii_alphanumeric() && c != '0');
        real.then(|| serial.to_uppercase())
    }

    /// Percent left, or `None` if there is no battery or the controller does not say.
    pub fn battery(&self) -> Option<Battery> {
        let mut percent = -1;
        // SAFETY: the joystick is open and the output is a local.
        let state = unsafe { SDL_GetJoystickPowerInfo(self.joystick, &raw mut percent) };
        let charging = state == SDL_POWERSTATE_CHARGING || state == SDL_POWERSTATE_CHARGED;
        let known = charging || state == SDL_POWERSTATE_ON_BATTERY;
        let percent = u8::try_from(percent).ok().filter(|p| known && *p <= 100)?;
        Some(Battery { percent, charging })
    }

    /// What the controller says about itself, if it does.
    pub fn is_wireless(&self) -> Option<bool> {
        // SAFETY: the joystick is open.
        let state = unsafe { SDL_GetJoystickConnectionState(self.joystick) };
        if state == SDL_JOYSTICK_CONNECTION_WIRELESS {
            Some(true)
        } else {
            (state == SDL_JOYSTICK_CONNECTION_WIRED).then_some(false)
        }
    }

    pub fn has_layout(&self) -> bool {
        !self.gamepad.is_null()
    }

    pub fn set_layout(&mut self, mapping: &str) {
        // SAFETY: SDL copies the mapping; the gamepad pointer is only stored if valid.
        unsafe {
            SDL_SetGamepadMapping(SDL_JoystickID(self.id), c(mapping).as_ptr());
            if self.gamepad.is_null() {
                self.gamepad = SDL_OpenGamepad(SDL_JoystickID(self.id));
            }
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)] // counts come from SDL as c_int
    pub fn raw(&self) -> RawState {
        let j = self.joystick;
        // SAFETY: the joystick is open and every index is below the count SDL gave.
        unsafe {
            RawState {
                axes: (0..self.axes)
                    .map(|i| SDL_GetJoystickAxis(j, i as c_int))
                    .collect(),
                buttons: (0..self.buttons)
                    .map(|i| SDL_GetJoystickButton(j, i as c_int))
                    .collect(),
                hats: (0..self.hats)
                    .map(|i| SDL_GetJoystickHat(j, i as c_int))
                    .collect(),
            }
        }
    }

    pub fn state(&self) -> SdlState {
        let g = self.gamepad;
        // SAFETY: SDL accepts a null gamepad here and reports it as idle.
        let axis = |a| unsafe { SDL_GetGamepadAxis(g, a) };
        SdlState {
            buttons: BUTTONS
                .iter()
                .filter(|(from, _)| unsafe { SDL_GetGamepadButton(g, *from) })
                .fold(0, |all, (_, to)| all | to),
            left: (axis(SDL_GAMEPAD_AXIS_LEFTX), axis(SDL_GAMEPAD_AXIS_LEFTY)),
            right: (axis(SDL_GAMEPAD_AXIS_RIGHTX), axis(SDL_GAMEPAD_AXIS_RIGHTY)),
            left_trigger: axis(SDL_GAMEPAD_AXIS_LEFT_TRIGGER),
            right_trigger: axis(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER),
        }
    }

    /// Reads what the controller has. Needs a layout, because SDL only looks closer then.
    pub fn facts(&self) -> Facts {
        let g = self.gamepad;
        // SAFETY: the joystick is open, and SDL accepts a null gamepad and reports nothing for it.
        unsafe {
            let properties = SDL_GetJoystickProperties(self.joystick);
            let can = |name| SDL_GetBooleanProperty(properties, name, false);
            let (model, family) = match SDL_GetRealGamepadType(g) {
                SDL_GAMEPAD_TYPE_XBOX360 => ("Xbox 360", Family::Xbox),
                SDL_GAMEPAD_TYPE_XBOXONE => ("Xbox One / Series", Family::Xbox),
                SDL_GAMEPAD_TYPE_PS3 => ("PlayStation 3", Family::PlayStation),
                SDL_GAMEPAD_TYPE_PS4 => ("PlayStation 4", Family::PlayStation),
                SDL_GAMEPAD_TYPE_PS5 => ("PlayStation 5", Family::PlayStation),
                SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_PRO => {
                    ("Nintendo Switch Pro Controller", Family::Other)
                }
                SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_LEFT
                | SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_RIGHT
                | SDL_GAMEPAD_TYPE_NINTENDO_SWITCH_JOYCON_PAIR => {
                    ("Nintendo Switch Joy-Con", Family::Other)
                }
                SDL_GAMEPAD_TYPE_GAMECUBE => ("Nintendo GameCube", Family::Other),
                SDL_GAMEPAD_TYPE_STEAM => ("Steam Controller", Family::Other),
                _ => ("", Family::Other),
            };
            let small = |n: c_int| u8::try_from(n).unwrap_or(0);
            Facts {
                model: model.into(),
                family,
                firmware: SDL_GetJoystickFirmwareVersion(self.joystick),
                rumble: can(SDL_PROP_JOYSTICK_CAP_RUMBLE_BOOLEAN),
                trigger_rumble: can(SDL_PROP_JOYSTICK_CAP_TRIGGER_RUMBLE_BOOLEAN),
                light: can(SDL_PROP_JOYSTICK_CAP_RGB_LED_BOOLEAN)
                    || can(SDL_PROP_JOYSTICK_CAP_MONO_LED_BOOLEAN),
                gyroscope: SDL_GamepadHasSensor(g, SDL_SENSOR_GYRO),
                accelerometer: SDL_GamepadHasSensor(g, SDL_SENSOR_ACCEL),
                touchpads: (0..SDL_GetNumGamepadTouchpads(g))
                    .map(|i| small(SDL_GetNumGamepadTouchpadFingers(g, i)))
                    .collect(),
                buttons: BUTTONS
                    .iter()
                    .filter(|(b, _)| SDL_GamepadHasButton(g, *b))
                    .fold(0, |all, (_, bit)| all | bit),
                extras: EXTRAS
                    .iter()
                    .filter(|(b, _)| SDL_GamepadHasButton(g, *b))
                    .map(|(_, extra)| *extra)
                    .collect(),
            }
        }
    }

    pub fn extras(&self, facts: &Facts) -> Vec<bool> {
        EXTRAS
            .iter()
            .filter(|(_, extra)| facts.extras.contains(extra))
            // SAFETY: SDL accepts a null gamepad here and reports it as idle.
            .map(|(b, _)| unsafe { SDL_GetGamepadButton(self.gamepad, *b) })
            .collect()
    }

    /// The fingers on each touchpad.
    pub fn touches(&self, facts: &Facts) -> Vec<Vec<(f32, f32)>> {
        let finger = |pad: usize, finger: u8| {
            let (mut down, mut x, mut y, mut pressure) = (false, 0.0, 0.0, 0.0);
            // SAFETY: the outputs are locals, and SDL checks the numbers.
            let read = unsafe {
                SDL_GetGamepadTouchpadFinger(
                    self.gamepad,
                    c_int::try_from(pad).unwrap_or(0),
                    finger.into(),
                    &raw mut down,
                    &raw mut x,
                    &raw mut y,
                    &raw mut pressure,
                )
            };
            (read && down).then_some((x, y))
        };
        let pads = facts.touchpads.iter().enumerate();
        pads.map(|(pad, fingers)| (0..*fingers).filter_map(|f| finger(pad, f)).collect())
            .collect()
    }

    pub fn set_sensors(&self, on: bool) {
        for sensor in [SDL_SENSOR_GYRO, SDL_SENSOR_ACCEL] {
            // SAFETY: SDL refuses a sensor that the gamepad does not have.
            unsafe { SDL_SetGamepadSensorEnabled(self.gamepad, sensor, on) };
        }
    }

    /// Motor strengths 0..255, until changed or the time is up.
    pub fn rumble(&self, large: u8, small: u8, milliseconds: u32) {
        // SAFETY: SDL accepts a null gamepad and does nothing.
        unsafe {
            SDL_RumbleGamepad(
                self.gamepad,
                u16::from(large) * 257,
                u16::from(small) * 257,
                milliseconds,
            )
        };
    }
}

impl Drop for OpenDevice {
    fn drop(&mut self) {
        // SAFETY: both were opened by us and are closed once; SDL ignores null.
        unsafe {
            SDL_CloseGamepad(self.gamepad);
            SDL_CloseJoystick(self.joystick);
        }
    }
}
