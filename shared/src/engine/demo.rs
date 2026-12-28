//! Simulated controllers, for tests and for working on the UI without hardware (debug builds only).

use std::ffi::{CString, c_void};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use sdl3_sys::joystick::*;
use sdl3_sys::sensor::{SDL_SENSOR_ACCEL, SDL_SENSOR_GYRO};
use sdl3_sys::timer::SDL_GetTicksNS;

pub struct SimulatedPad {
    id: SDL_JoystickID,
    joystick: *mut SDL_Joystick,
    /// Large and small motor strength; SDL holds a pointer to it.
    motors: Box<AtomicU32>,
}

unsafe extern "C" fn on_sensors(_: *mut c_void, _: bool) -> bool {
    true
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
        Self::attach_with(name, product, axes, buttons, wheel, false)
    }

    /// `modern` adds a touchpad and motion sensors.
    #[must_use]
    pub fn attach_with(
        name: &str,
        product: u16,
        axes: u16,
        buttons: u16,
        wheel: bool,
        modern: bool,
    ) -> Option<Self> {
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
        let touchpads = [SDL_VirtualJoystickTouchpadDesc {
            nfingers: 2,
            ..Default::default()
        }];
        let sensors =
            [SDL_SENSOR_GYRO, SDL_SENSOR_ACCEL].map(|kind| SDL_VirtualJoystickSensorDesc {
                r#type: kind,
                rate: 250.0,
            });
        if modern {
            (desc.ntouchpads, desc.touchpads) = (1, touchpads.as_ptr());
            (desc.nsensors, desc.sensors) = (2, sensors.as_ptr());
            desc.SetSensorsEnabled = Some(on_sensors);
        }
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
    pub fn finger(&self, finger: i32, at: Option<(f32, f32)>) {
        let (x, y) = at.unwrap_or_default();
        // SAFETY: the joystick is open.
        unsafe {
            SDL_SetJoystickVirtualTouchpad(self.joystick, 0, finger, at.is_some(), x, y, 1.0)
        };
    }
    /// Radians per second and metres per second squared.
    pub fn motion(&self, gyroscope: [f32; 3], accelerometer: [f32; 3]) {
        // SAFETY: the joystick is open, and the lengths match.
        unsafe {
            let now = SDL_GetTicksNS();
            for (sensor, data) in [
                (SDL_SENSOR_GYRO, gyroscope),
                (SDL_SENSOR_ACCEL, accelerometer),
            ] {
                SDL_SendJoystickVirtualSensorData(self.joystick, sensor, now, data.as_ptr(), 3);
            }
        }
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
        let Some(pad) = SimulatedPad::attach_with("Rexus GX300 (demo)", 1, 4, 15, false, true)
        else {
            return;
        };
        for t in (0u32..).map(|i| f64::from(i) * 0.016) {
            pad.axis(0, (t.cos() * 30000.0) as i16);
            pad.axis(1, (t.sin() * 30000.0) as i16);
            pad.button(0, t % 2.0 < 1.0);
            pad.button(9, t % 3.0 < 1.5);
            pad.hat(if t % 4.0 < 2.0 { 1 } else { 2 });
            let sway = (t.sin() * 0.5) as f32;
            pad.motion([sway, 0.0, -sway], [sway * 4.0, 9.6, sway * 3.0]);
            pad.finger(0, (t % 5.0 < 3.0).then_some((0.5 + sway * 0.8, 0.5)));
            std::thread::sleep(Duration::from_millis(16));
        }
    });
}
