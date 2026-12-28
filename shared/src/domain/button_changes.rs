//! Single-button changes on top of a base layout, stored as Xbox button -> binding ("" for none).
//! Picking a control that is already in use swaps the two, so no button is lost by accident.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::capture::{Capture, Kind};
use super::recorder::{STEPS, Step};

pub type Changes = BTreeMap<String, String>;

/// One changed button, described for the player.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub target: String,
    pub text: String,
}

fn buttons() -> impl Iterator<Item = &'static Step> {
    STEPS.iter().filter(|s| s.kind != Kind::Stick)
}

fn button(target: &str) -> Option<&'static Step> {
    buttons().find(|b| b.target == target)
}

#[must_use]
pub fn is_button(target: &str) -> bool {
    button(target).is_some()
}

#[must_use]
pub fn label(target: &str) -> &'static str {
    button(target).map_or("", |b| b.label)
}

/// The mapping string to give SDL.
#[must_use]
pub fn apply(base: &str, changes: &Changes) -> String {
    if changes.is_empty() {
        return base.into();
    }
    let mut out: Vec<String> = base.split(',').take(2).map(Into::into).collect();
    out.extend(
        changes
            .iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!("{k}:{v}")),
    );
    // Paddles and other extras have no Xbox equivalent, so they give way to a control the player picked.
    let kept = |k: &str, v: &str| {
        !changes.contains_key(k) && (is_button(k) || !changes.values().any(|c| overlaps(c, v)))
    };
    out.extend(
        fields(base)
            .filter(|(k, v)| kept(k, v))
            .map(|(k, v)| format!("{k}:{v}")),
    );
    out.join(",") + ","
}

/// Makes a button use the captured control. `Err` carries the reason if that is not possible.
///
/// # Errors
/// If nothing usable was pressed, or a stick was moved.
pub fn assign(
    base: &str,
    changes: &Changes,
    target: &str,
    capture: &Capture,
) -> Result<(Changes, String), String> {
    let original = effective(base, &Changes::new());
    let mut now = effective(base, changes);
    let kind = button(target).ok_or("Tombol tidak dikenal.")?.kind;
    let sticks: Vec<&str> = fields(base)
        .filter(|(k, _)| is_stick(k))
        .map(|(_, v)| v)
        .collect();

    let captured = capture.bindings(kind);
    let usable: Vec<&String> = captured
        .iter()
        .filter(|c| !sticks.iter().any(|s| overlaps(s, c)))
        .collect();
    let Some(&first) = usable.first() else {
        return Err(if captured.is_empty() {
            "Tidak ada tombol yang terbaca. Coba lagi.".into()
        } else {
            "Itu gerakan stik. Tekan tombol atau trigger.".into()
        });
    };

    // A control can be readable in two ways. The one already in the layout keeps swaps reversible.
    let in_use = |c: &str| now.values().any(|v| overlaps(v, c));
    let chosen = if kind == Kind::Trigger {
        first.clone()
    } else {
        usable
            .iter()
            .find(|c| in_use(c))
            .copied()
            .unwrap_or(first)
            .clone()
    };
    let same_control: Vec<&String> = if capture.is_one_control() {
        usable
    } else {
        vec![&chosen]
    };
    let others: Vec<String> = buttons()
        .filter(|b| b.target != target && same_control.iter().any(|c| overlaps(c, &now[b.target])))
        .map(|b| b.target.to_owned())
        .collect();

    let old = now
        .insert(target.into(), chosen.clone())
        .unwrap_or_default();
    for (i, other) in others.iter().enumerate() {
        now.insert(
            other.clone(),
            if i == 0 { old.clone() } else { String::new() },
        );
    }

    let (me, uses) = (label(target), describe(&chosen, &original));
    let message = match others.first() {
        None => format!("{me} sekarang memakai {uses}."),
        Some(other) if !old.is_empty() => format!("{me} dan {} ditukar.", label(other)),
        Some(other) => format!(
            "{me} sekarang memakai {uses}. {} tidak punya tombol lagi.",
            label(other)
        ),
    };
    Ok((difference(&original, now), message))
}

/// Gives one button its base control back, swapping with whichever button has it now.
#[must_use]
pub fn reset(base: &str, changes: &Changes, target: &str) -> Changes {
    let original = effective(base, &Changes::new());
    let mut now = effective(base, changes);
    let Some(wanted) = original.get(target).cloned() else {
        return changes.clone();
    };
    let mut released = now
        .insert(target.into(), wanted.clone())
        .unwrap_or_default();
    let others: Vec<String> = now
        .iter()
        .filter(|(k, v)| *k != target && overlaps(v, &wanted))
        .map(|(k, _)| k.clone())
        .collect();
    for other in others {
        now.insert(other, std::mem::take(&mut released));
    }
    // Nobody took the released control, so hand it back to the button that lost it.
    if !released.is_empty()
        && !now.values().any(|v| overlaps(v, &released))
        && let Some(owner) = owner(&released, &original)
        && now[owner].is_empty()
    {
        now.insert(owner.into(), released);
    }
    difference(&original, now)
}

#[must_use]
pub fn list(base: &str, changes: &Changes) -> Vec<Change> {
    let original = effective(base, &Changes::new());
    buttons()
        .filter_map(|b| {
            let uses = describe(changes.get(b.target)?, &original);
            Some(Change {
                target: b.target.into(),
                text: format!("{} memakai {uses}", b.label),
            })
        })
        .collect()
}

fn owner(binding: &str, original: &BTreeMap<String, String>) -> Option<&'static str> {
    buttons()
        .map(|b| b.target)
        .find(|t| overlaps(&original[*t], binding))
}

fn describe(binding: &str, original: &BTreeMap<String, String>) -> String {
    if binding.is_empty() {
        return "tidak ada tombol".into();
    }
    if let Some(owner) = owner(binding, original) {
        return format!("{} kamu", label(owner));
    }
    match binding
        .strip_prefix('b')
        .and_then(|n| n.parse::<u32>().ok())
    {
        Some(n) => format!("tombol tambahan {}", n + 1),
        None => "kontrol tambahan".into(),
    }
}

fn effective(base: &str, changes: &Changes) -> BTreeMap<String, String> {
    buttons()
        .map(|b| {
            let from_base = || {
                fields(base)
                    .find(|(k, _)| *k == b.target)
                    .map(|(_, v)| v.to_owned())
            };
            (
                b.target.to_owned(),
                changes
                    .get(b.target)
                    .cloned()
                    .or_else(from_base)
                    .unwrap_or_default(),
            )
        })
        .collect()
}

fn difference(original: &BTreeMap<String, String>, now: BTreeMap<String, String>) -> Changes {
    now.into_iter().filter(|(k, v)| original[k] != *v).collect()
}

/// The `key:value` fields after the GUID and name.
fn fields(mapping: &str) -> impl Iterator<Item = (&str, &str)> {
    mapping.split(',').skip(2).filter_map(|f| f.split_once(':'))
}

fn is_stick(key: &str) -> bool {
    matches!(
        key.trim_start_matches(['+', '-']),
        "leftx" | "lefty" | "rightx" | "righty"
    )
}

/// True if both read the same control. The two halves of one axis are separate controls.
fn overlaps(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim_end_matches('~'), b.trim_end_matches('~'));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let half = |s: &str| s.starts_with(['+', '-']);
    a == b
        || (half(a) != half(b)
            && a.trim_start_matches(['+', '-']) == b.trim_start_matches(['+', '-']))
}

#[cfg(test)]
mod tests {
    use super::super::capture::RawState;
    use super::*;

    // Axis 4 is an analog L2 that rests at the minimum and also reports button 6. Button 12 is a spare paddle.
    const BASE: &str = "guid,Pad,a:b0,b:b1,x:b2,y:b3,leftshoulder:b4,rightshoulder:b5,lefttrigger:a4,righttrigger:b7,\
                        back:b8,start:b9,dpup:h0.1,leftx:a0,lefty:a1~,misc1:b12,platform:Windows,";

    fn pressed(buttons: &[usize], axis: Option<(usize, i16)>, hat: u8) -> Capture {
        let rest = RawState {
            axes: vec![0, 0, 0, 0, i16::MIN],
            buttons: vec![false; 14],
            hats: vec![0],
        };
        let mut s = rest.clone();
        s.hats[0] = hat;
        for b in buttons {
            s.buttons[*b] = true;
        }
        if let Some((i, v)) = axis {
            s.axes[i] = v;
        }
        let mut c = Capture::new(rest.clone());
        assert!(!c.update(&s) && c.update(&rest));
        c
    }
    fn none() -> Changes {
        Changes::new()
    }
    fn press(changes: &Changes, target: &str, button: usize) -> (Changes, String) {
        assign(BASE, changes, target, &pressed(&[button], None, 0)).unwrap()
    }
    fn has(changes: &Changes, field: &str) -> bool {
        apply(BASE, changes).split(',').any(|f| f == field)
    }

    #[test]
    fn no_changes_leave_the_layout_untouched() {
        assert_eq!(apply(BASE, &none()), BASE);
    }

    #[test]
    fn used_control_is_swapped_and_one_reset_undoes_it() {
        let (c, message) = press(&none(), "a", 1);
        assert_eq!(message, "A dan B ditukar.");
        let texts: Vec<String> = list(BASE, &c).into_iter().map(|c| c.text).collect();
        assert_eq!(texts, ["A memakai B kamu", "B memakai A kamu"]);
        assert!(has(&c, "a:b1") && has(&c, "b:b0") && has(&c, "lefty:a1~"));
        assert!(reset(BASE, &c, "a").is_empty() && reset(BASE, &c, "b").is_empty());
    }

    #[test]
    fn swapping_twice_returns_to_the_start() {
        assert!(press(&press(&none(), "a", 1).0, "a", 0).0.is_empty());
    }

    #[test]
    fn every_reset_order_of_a_longer_chain_ends_clean() {
        let c = press(&press(&none(), "a", 1).0, "b", 2).0;
        assert_eq!(c.len(), 3);
        for order in [
            ["a", "b", "x"],
            ["a", "x", "b"],
            ["b", "a", "x"],
            ["b", "x", "a"],
            ["x", "a", "b"],
            ["x", "b", "a"],
        ] {
            assert!(
                order
                    .iter()
                    .fold(c.clone(), |now, t| reset(BASE, &now, t))
                    .is_empty(),
                "{order:?}"
            );
        }
    }

    #[test]
    fn trigger_and_button_swap_without_losing_the_analog_axis() {
        let (c, _) = assign(BASE, &none(), "a", &pressed(&[6], Some((4, 32767)), 0)).unwrap();
        assert!(has(&c, "a:a4") && has(&c, "lefttrigger:b0"));
        assert!(reset(BASE, &c, "lefttrigger").is_empty());
    }

    #[test]
    fn spare_control_is_taken_from_extras() {
        let (c, message) = press(&none(), "a", 12);
        assert_eq!(message, "A sekarang memakai tombol tambahan 13.");
        assert!(has(&c, "a:b12") && !has(&c, "misc1:b12") && c.len() == 1);
    }

    #[test]
    fn unset_button_takes_the_control_and_resetting_returns_it() {
        let (c, message) = press(&none(), "guide", 0);
        assert_eq!(
            message,
            "Home sekarang memakai A kamu. A tidak punya tombol lagi."
        );
        assert!(!apply(BASE, &c).contains(",a:"));
        assert!(reset(BASE, &c, "guide").is_empty() && reset(BASE, &c, "a").is_empty());
    }

    #[test]
    fn sticks_are_refused() {
        assert!(
            assign(BASE, &none(), "a", &pressed(&[], Some((0, 32767)), 0))
                .unwrap_err()
                .contains("stik")
        );
    }

    #[test]
    fn dpad_can_be_used_for_a_button() {
        let (c, _) = assign(BASE, &none(), "x", &pressed(&[], None, 1)).unwrap();
        assert!(has(&c, "x:h0.1") && has(&c, "dpup:b2"));
    }

    #[test]
    fn two_buttons_pressed_together_change_only_one_pair() {
        let (c, _) = assign(BASE, &none(), "y", &pressed(&[0, 1], None, 0)).unwrap();
        assert_eq!(c.keys().collect::<Vec<_>>(), ["a", "y"]);
    }
}
