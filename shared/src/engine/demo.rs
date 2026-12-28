//! Simulated controllers, for tests and for working on the UI without hardware (debug builds only).

use std::ffi::{CString, c_void};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use sdl3_sys::joystick::*;

pub struct SimulatedPad {
    id: SDL_JoystickID,
    joystick: *mut SDL_Joystick,
    /// Large and small motor strength; SDL holds a pointer to it.
    motors: Box<AtomicU32>,
}

unsafe extern "C" fn on_rumble(motors: *mut c_void, large: u16, small: u16) -> bool {
    // SAFETY: `motors` is the counter of a pad that is still attached.
    let motors = unsafe { &*motors.cast::<AtomicU32>() };
    motors.store(u32::from(large) << 16 | u32::from(small), Ordering::SeqCst);
    true
}

// SAFETY: SDL locks joysticks internally, and only one thread uses a simulated pad at a time.
unsafe impl Send for SimulatedPad {}

impl SimulatedPad {
    /// Needs a running engine. Returns `None` if SDL refuses.
    #[must_use]
    pub fn attach(name: &str, product: u16, axes: u16, buttons: u16, wheel: bool) -> Option<Self> {
        let name = CString::new(name).ok()?;
        let mut desc = SDL_VirtualJoystickDesc::new();
        desc.r#type = u16::try_from(i32::from(if wheel {
            SDL_JOYSTICK_TYPE_WHEEL
        } else {
            SDL_JOYSTICK_TYPE_UNKNOWN
        }))
        .ok()?;
        (desc.vendor_id, desc.product_id) = (0x7E57, product);
        (desc.naxes, desc.nbuttons, desc.nhats) = (axes, buttons, 1);
        desc.name = name.as_ptr();
        let motors = Box::new(AtomicU32::new(0));
        desc.userdata = (&raw const *motors).cast_mut().cast();
        desc.Rumble = Some(on_rumble);
        // SAFETY: SDL copies the description; the pointer is checked.
        unsafe {
            let id = SDL_AttachVirtualJoystick(&raw const desc);
            let joystick = SDL_OpenJoystick(id);
            (id.0 != 0 && !joystick.is_null()).then_some(Self {
                id,
                joystick,
                motors,
            })
        }
    }
    pub fn button(&self, i: i32, down: bool) {
        // SAFETY: the joystick is open.
        unsafe { SDL_SetJoystickVirtualButton(self.joystick, i, down) };
    }
    pub fn axis(&self, i: i32, v: i16) {
        // SAFETY: the joystick is open.
        unsafe { SDL_SetJoystickVirtualAxis(self.joystick, i, v) };
    }
    /// How strongly the controller vibrates now: large and small motor, 0..65535.
    #[must_use]
    pub fn motors(&self) -> (u32, u32) {
        let v = self.motors.load(Ordering::SeqCst);
        (v >> 16, v & 0xFFFF)
    }
    pub fn hat(&self, v: u8) {
        // SAFETY: the joystick is open.
        unsafe { SDL_SetJoystickVirtualHat(self.joystick, 0, v) };
    }
}

impl Drop for SimulatedPad {
    fn drop(&mut self) {
        // SAFETY: opened and attached by us, released once.
        unsafe {
            SDL_CloseJoystick(self.joystick);
            SDL_DetachVirtualJoystick(self.id);
        }
    }
}

/// Plugs in a pad that moves by itself.
#[allow(clippy::cast_possible_truncation)]
pub fn run_moving_pad() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(800));
        let Some(pad) = SimulatedPad::attach("Rexus GX300 (demo)", 1, 4, 15, false) else {
            return;
        };
        for t in (0u32..).map(|i| f64::from(i) * 0.016) {
            pad.axis(0, (t.cos() * 30000.0) as i16);
            pad.axis(1, (t.sin() * 30000.0) as i16);
            pad.button(0, t % 2.0 < 1.0);
            pad.button(9, t % 3.0 < 1.5);
            pad.hat(if t % 4.0 < 2.0 { 1 } else { 2 });
            std::thread::sleep(Duration::from_millis(16));
        }
    });
}
