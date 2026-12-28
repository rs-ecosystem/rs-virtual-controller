//! Which way the gamepad points, from its gyroscope and accelerometer.
//!
//! The axes are SDL's: X to the right, Y up and Z towards the player. The gyroscope is quick but
//! drifts; gravity corrects its tilt slowly. Nothing corrects the heading, so it can be recentred.

/// How strongly gravity pulls the tilt back, per second.
const PULL: f32 = 2.0;
/// Outside these, in m/s², the gamepad is being shaken and gravity cannot be told apart.
const GRAVITY: std::ops::Range<f32> = 7.0..12.5;
/// A longer gap means that samples were missed.
const LONGEST_STEP: f32 = 0.1;

type Vector = [f32; 3];

#[derive(Clone, Debug)]
pub struct Motion {
    /// The gamepad's own axes, as seen by the player: rotation as a unit quaternion (w, x, y, z).
    turn: [f32; 4],
    up: Option<Vector>,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            turn: [1.0, 0.0, 0.0, 0.0],
            up: None,
        }
    }
}

impl Motion {
    pub fn accelerometer(&mut self, a: Vector) {
        let strength = length(a);
        let first = self.up.is_none();
        self.up = GRAVITY
            .contains(&strength)
            .then(|| a.map(|v| v / strength))
            .or(self.up);
        if first {
            self.recentre();
        }
    }

    /// `seconds` since the sample before.
    pub fn gyroscope(&mut self, turning: Vector, seconds: f32) {
        let dt = seconds.clamp(0.0, LONGEST_STEP);
        let mut w = turning;
        if let Some(up) = self.up {
            let error = cross(up, self.expected_up());
            for i in 0..3 {
                w[i] += error[i] * PULL;
            }
        }
        let half = w.map(|v| v * dt / 2.0);
        self.turn = normalized(product(self.turn, [1.0, half[0], half[1], half[2]]));
    }

    /// Straight ahead is where it points now. The tilt is known from gravity.
    pub fn recentre(&mut self) {
        let Some(up) = self.up else {
            self.turn = [1.0, 0.0, 0.0, 0.0];
            return;
        };
        // The shortest turn that brings the measured "up" to the real one.
        let axis = cross(up, [0.0, 1.0, 0.0]);
        let w = 1.0 + up[1];
        self.turn = if w < 1e-3 {
            [0.0, 0.0, 0.0, 1.0] // upside down
        } else {
            normalized([w, axis[0], axis[1], axis[2]])
        };
        let [_, yaw, _] = self.radians();
        let (s, c) = (-yaw / 2.0).sin_cos();
        self.turn = normalized(product([c, 0.0, s, 0.0], self.turn));
    }

    /// Pitch, yaw and roll in degrees. Positive is nose up, to the left, and anticlockwise.
    #[must_use]
    pub fn degrees(&self) -> Vector {
        self.radians().map(f32::to_degrees)
    }

    fn radians(&self) -> Vector {
        let [w, x, y, z] = self.turn;
        [
            (2.0 * (w * x - y * z)).clamp(-1.0, 1.0).asin(),
            (2.0 * (x * z + w * y)).atan2(1.0 - 2.0 * (x * x + y * y)),
            (2.0 * (x * y + w * z)).atan2(1.0 - 2.0 * (x * x + z * z)),
        ]
    }

    /// Up, seen from the gamepad.
    fn expected_up(&self) -> Vector {
        let [w, x, y, z] = self.turn;
        [
            2.0 * (x * y + w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - w * x),
        ]
    }
}

fn length(v: Vector) -> f32 {
    v.iter().map(|c| c * c).sum::<f32>().sqrt()
}
fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn product(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
        a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
        a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
        a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
    ]
}
fn normalized(q: [f32; 4]) -> [f32; 4] {
    let n = q.iter().map(|c| c * c).sum::<f32>().sqrt();
    q.map(|c| c / n)
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: f32 = 9.81;

    fn near(a: Vector, b: Vector) {
        for i in 0..3 {
            assert!((a[i] - b[i]).abs() < 1.5, "{a:?} is not {b:?}");
        }
    }

    #[test]
    fn lying_flat_is_level() {
        let mut m = Motion::default();
        m.accelerometer([0.0, G, 0.0]);
        near(m.degrees(), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn gravity_gives_the_tilt_at_once() {
        let (s, c) = 30f32.to_radians().sin_cos();
        let mut m = Motion::default();
        // Nose up by 30 degrees: gravity shows partly along the axis towards the player.
        m.accelerometer([0.0, G * c, -G * s]);
        near(m.degrees(), [30.0, 0.0, 0.0]);
        let mut m = Motion::default();
        m.accelerometer([G * s, G * c, 0.0]);
        near(m.degrees(), [0.0, 0.0, 30.0]);
    }

    #[test]
    fn turning_changes_the_heading_until_it_is_recentred() {
        let mut m = Motion::default();
        m.accelerometer([0.0, G, 0.0]);
        for _ in 0..250 {
            m.gyroscope([0.0, 90f32.to_radians(), 0.0], 0.004);
        }
        near(m.degrees(), [0.0, 90.0, 0.0]);
        m.recentre();
        near(m.degrees(), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn gyroscope_and_gravity_agree_on_each_direction() {
        for axis in 0..3 {
            let mut m = Motion::default();
            m.accelerometer([0.0, G, 0.0]);
            let mut w = [0.0; 3];
            w[axis] = 40f32.to_radians();
            for i in 1..=250u16 {
                let (s, c) = (f32::from(i) * 0.16).to_radians().sin_cos();
                let up = [[0.0, c, -s], [0.0, 1.0, 0.0], [s, c, 0.0]][axis];
                m.accelerometer(up.map(|v| v * G));
                m.gyroscope(w, 0.004);
            }
            let mut expected = [0.0; 3];
            expected[axis] = 40.0;
            near(m.degrees(), expected);
        }
    }

    #[test]
    fn drift_is_pulled_back_by_gravity() {
        let mut m = Motion::default();
        m.accelerometer([0.0, G, 0.0]);
        for _ in 0..5000 {
            m.gyroscope([0.02, 0.0, -0.02], 0.004);
        }
        near(m.degrees(), [0.5, 0.0, -0.5]);
    }
}
