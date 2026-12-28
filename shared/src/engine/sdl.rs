//! The few SDL calls the engine needs, wrapped so the rest of it is safe code.

use std::ffi::{CStr, CString, c_char, c_int};

use sdl3_sys::events::{
    SDL_EVENT_JOYSTICK_ADDED, SDL_EVENT_JOYSTICK_REMOVED, SDL_Event, SDL_PollEvent,
    SDL_WaitEventTimeout,
};
use sdl3_sys::gamepad::*;
use sdl3_sys::guid::SDL_GUIDToString;
use sdl3_sys::hints::SDL_SetHint;
use sdl3_sys::init::{SDL_INIT_GAMEPAD, SDL_Init, SDL_Quit};
use sdl3_sys::joystick::*;
use sdl3_sys::main::SDL_SetMainReady;
use sdl3_sys::platform::SDL_GetPlatform;
use sdl3_sys::stdinc::SDL_free;

use crate::domain::capture::RawState;
use crate::domain::report::{SdlState, button};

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
                return Err(format!("Input kontroler tidak bisa dimulai: {error}"));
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

    /// Sleeps until something happens, at most 10 ms.
    #[allow(clippy::unused_self)] // needs SDL running
    pub fn events(&self) -> Vec<DeviceEvent> {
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
                }
                more = SDL_PollEvent(&raw mut e);
            }
        }
        found
    }
}

impl Drop for Sdl {
    fn drop(&mut self) {
        // SAFETY: every controller has been closed by its owner before SDL is dropped.
        unsafe { SDL_Quit() };
    }
}

pub struct Info {
    pub name: String,
    pub guid: String,
    pub path: Option<String>,
    pub vendor_id: u16,
    pub product_id: u16,
}

pub fn info(id: Id) -> Info {
    let id = SDL_JoystickID(id);
    let mut guid = [0 as c_char; 33];
    // SAFETY: plain queries; the GUID buffer has the 33 bytes SDL asks for.
    unsafe {
        SDL_GUIDToString(SDL_GetJoystickGUIDForID(id), guid.as_mut_ptr(), 33);
        Info {
            name: text(SDL_GetJoystickNameForID(id)).unwrap_or_else(|| "Controller".into()),
            guid: text(guid.as_ptr()).unwrap_or_default(),
            path: text(SDL_GetJoystickPathForID(id)),
            vendor_id: SDL_GetJoystickVendorForID(id),
            product_id: SDL_GetJoystickProductForID(id),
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
    /// Wheels, sticks and other things that are not gamepads say so here.
    pub maybe_gamepad: bool,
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
            let kind = SDL_GetJoystickTypeForID(SDL_JoystickID(id));
            Some(Self {
                id,
                joystick,
                gamepad: std::ptr::null_mut(),
                axes: count(SDL_GetNumJoystickAxes(joystick)),
                buttons: count(SDL_GetNumJoystickButtons(joystick)),
                hats: count(SDL_GetNumJoystickHats(joystick)),
                maybe_gamepad: kind == SDL_JOYSTICK_TYPE_UNKNOWN
                    || kind == SDL_JOYSTICK_TYPE_GAMEPAD,
            })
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

    /// Motor strengths 0..255, for two seconds.
    pub fn rumble(&self, large: u8, small: u8) {
        // SAFETY: SDL accepts a null gamepad and does nothing.
        unsafe {
            SDL_RumbleGamepad(
                self.gamepad,
                u16::from(large) * 257,
                u16::from(small) * 257,
                2000,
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
