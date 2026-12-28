//! Best-guess layout for controllers that are missing from the community database.
//! The rules follow what most D-Input entries in that database look like.

use std::fmt::Write;

/// Android-style pads expose the unused C and Z buttons, so they report at least this many.
const ANDROID_STYLE_BUTTONS: usize = 13;

/// Android order: A B C X Y Z L1 R1 L2 R2 Select Start Mode L3 R3.
const ANDROID: [&str; 15] = [
    "a",
    "b",
    "",
    "x",
    "y",
    "",
    "leftshoulder",
    "rightshoulder",
    "lefttrigger",
    "righttrigger",
    "back",
    "start",
    "guide",
    "leftstick",
    "rightstick",
];

/// Classic D-Input order: X A B Y L1 R1 L2 R2 Select Start L3 R3 Mode.
const CLASSIC: [&str; 13] = [
    "x",
    "a",
    "b",
    "y",
    "leftshoulder",
    "rightshoulder",
    "lefttrigger",
    "righttrigger",
    "back",
    "start",
    "leftstick",
    "rightstick",
    "guide",
];

/// `resting_axes` are the axis values while nobody touches the controller.
#[must_use]
pub fn mapping(
    guid: &str,
    name: &str,
    resting_axes: &[i16],
    buttons: usize,
    hats: usize,
    platform: &str,
) -> String {
    let order: &[&str] = if buttons >= ANDROID_STYLE_BUTTONS {
        &ANDROID
    } else {
        &CLASSIC
    };
    let mut map = format!("{guid},{},", safe_name(name));
    for (i, target) in order
        .iter()
        .enumerate()
        .take(buttons)
        .filter(|(_, t)| !t.is_empty())
    {
        let _ = write!(map, "{target}:b{i},");
    }
    if hats > 0 {
        map.push_str("dpup:h0.1,dpright:h0.2,dpdown:h0.4,dpleft:h0.8,");
    }
    if resting_axes.len() >= 2 {
        map.push_str("leftx:a0,lefty:a1,");
    }
    if let Some((x, y)) = right_stick(resting_axes) {
        let _ = write!(map, "rightx:a{x},righty:a{y},");
    }
    let _ = write!(map, "platform:{platform},");
    map
}

/// Sticks rest in the middle while analog triggers rest at the minimum, which tells them
/// apart even when the axis order differs between brands.
fn right_stick(resting: &[i16]) -> Option<(usize, usize)> {
    if resting.len() < 4 {
        return None;
    }
    let centred: Vec<usize> = (2..resting.len())
        .filter(|i| resting[*i].unsigned_abs() < 16000)
        .collect();
    // Five centred axes means axis 2 is a combined trigger axis, which also rests in the middle.
    if resting.len() == 5 && centred.len() == 3 {
        return Some((3, 4));
    }
    Some(match centred[..] {
        [x, y, ..] => (x, y),
        _ => (2, 3),
    })
}

/// Commas separate fields in a mapping string, so they cannot appear in the name.
#[must_use]
pub fn safe_name(name: &str) -> String {
    let clean = name.replace(',', " ");
    let clean = clean.trim();
    if clean.is_empty() {
        "Controller".into()
    } else {
        clean.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(rest: &[i16], buttons: usize, wanted: &[&str]) {
        let m = mapping("guid", "A, B", rest, buttons, 1, "Windows");
        let fields: Vec<&str> = m.split(',').collect();
        for w in wanted {
            assert!(fields.contains(w), "{w} not in {m}");
        }
    }

    #[test]
    fn many_buttons_use_the_android_order() {
        has(
            &[0; 4],
            15,
            &[
                "a:b0",
                "x:b3",
                "rightshoulder:b7",
                "righttrigger:b9",
                "start:b11",
                "rightstick:b14",
            ],
        );
    }

    #[test]
    fn few_buttons_use_the_classic_order() {
        has(&[0; 4], 12, &["a:b1", "x:b0", "lefttrigger:b6", "start:b9"]);
    }

    #[test]
    fn right_stick_is_found_from_resting_positions() {
        const MIN: i16 = i16::MIN;
        for (rest, x, y) in [
            (&[0, 0, 0, 0][..], 2, 3),
            (&[0, 0, MIN, 0, 0, MIN], 3, 4),
            (&[0, 0, 0, MIN, MIN, 0], 2, 5),
            (&[0, 0, 0, 0, 0], 3, 4),
        ] {
            has(
                rest,
                13,
                &[&format!("rightx:a{x}"), &format!("righty:a{y}")],
            );
        }
    }

    #[test]
    fn name_cannot_break_the_format() {
        assert!(mapping("guid", "A, B", &[0, 0], 8, 1, "Windows").starts_with("guid,A  B,"));
        assert_eq!(safe_name(" , "), "Controller");
    }
}
