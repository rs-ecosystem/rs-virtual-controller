//! The player's own mapping on top of an automatic layout, stored as control -> binding ("" for
//! nothing). SDL reads each input for one control only, so picking one that is already in use swaps
//! the two, and no button is lost by accident.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::capture::{Capture, Kind};
use super::controls::{CONTROLS, Control, control};

/// Control -> binding, in SDL's notation. As changes, it holds only what differs from the layout.
pub type Bindings = BTreeMap<String, String>;

/// What a change did, for the player.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Note {
    Swapped {
        target: String,
        with: String,
    },
    /// `lost` are the controls that have nothing now.
    Uses {
        target: String,
        binding: String,
        lost: Vec<String>,
    },
    /// Time ran out.
    NothingPressed {
        target: String,
    },
    /// Something moved, but not enough to tell what.
    Unclear,
    /// The stick was moved while a button was asked for. Chosen from the list it is accepted.
    ThatIsAStick,
}

/// One input of a gamepad, read from a binding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Button(usize),
    /// One half of an axis, or all of it: -1, 1 or 0.
    Axis(usize, i8),
    /// The direction is 1 up, 2 right, 4 down, 8 left.
    Hat(usize, u8),
}

impl Input {
    #[must_use]
    pub fn parse(binding: &str) -> Option<Self> {
        let b = binding.trim_end_matches('~');
        let (half, rest) = match b.as_bytes().first()? {
            b'+' => (1, &b[1..]),
            b'-' => (-1, &b[1..]),
            _ => (0, b),
        };
        let number = |s: &str| s.parse().ok().filter(|n| *n < 256);
        if let Some(n) = rest.strip_prefix('a') {
            return Some(Self::Axis(number(n)?, half));
        }
        if half != 0 {
            return None;
        }
        if let Some(n) = rest.strip_prefix('b') {
            return Some(Self::Button(number(n)?));
        }
        let (hat, direction) = rest.strip_prefix('h')?.split_once('.')?;
        let direction = direction.parse().ok()?;
        matches!(direction, 1 | 2 | 4 | 8).then_some(Self::Hat(number(hat)?, direction))
    }

    #[must_use]
    pub fn binding(self) -> String {
        match self {
            Self::Button(n) => format!("b{n}"),
            Self::Axis(n, half) => format!(
                "{}a{n}",
                match half {
                    1 => "+",
                    -1 => "-",
                    _ => "",
                }
            ),
            Self::Hat(n, direction) => format!("h{n}.{direction}"),
        }
    }
}

/// The mapping string to give SDL.
#[must_use]
pub fn apply(base: &str, changes: &Bindings) -> String {
    if changes.is_empty() {
        return base.into();
    }
    let now = effective(base, changes);
    // A stick axis is written as two halves once either direction differs.
    let changed = |c: &Control| match c.kind {
        Kind::Stick => ["+", "-"]
            .iter()
            .any(|h| changes.contains_key(&format!("{h}{}", axis_name(c.target)))),
        _ => changes.contains_key(c.target),
    };
    let mut out: Vec<String> = base.split(',').take(2).map(Into::into).collect();
    let used: Vec<&str> = CONTROLS
        .iter()
        .filter(|c| changed(c))
        .map(|c| now[c.target].as_str())
        .filter(|b| !b.is_empty())
        .collect();
    out.extend(
        CONTROLS
            .iter()
            .filter(|c| changed(c) && !now[c.target].is_empty())
            .map(|c| format!("{}:{}", c.target, now[c.target])),
    );
    // Paddles and other extras do not exist on a virtual controller, so they give way.
    let kept = |k: &str, v: &str| {
        let name = axis_name(k);
        match CONTROLS
            .iter()
            .find(|c| c.target == k || (c.kind == Kind::Stick && axis_name(c.target) == name))
        {
            Some(c) => !changed(c),
            None => !used.iter().any(|u| overlaps(u, v)),
        }
    };
    out.extend(
        fields(base)
            .filter(|(k, v)| kept(k, v))
            .map(|(k, v)| format!("{k}:{v}")),
    );
    out.join(",") + ","
}

/// Makes a control use what the player pressed.
///
/// # Errors
/// If nothing usable was pressed. With `sticks_are_known`, a stick does not count for a button: it
/// was most likely bumped, and losing it would hurt more than asking again.
pub fn assign_pressed(
    base: &str,
    changes: &Bindings,
    target: &str,
    pressed: &Capture,
    sticks_are_known: bool,
) -> Result<(Bindings, Note), Note> {
    let Some(c) = control(target) else {
        return Err(Note::Unclear);
    };
    let now = effective(base, changes);
    let found = pressed.bindings(c.kind);
    let is_a_stick = |binding: &str| {
        CONTROLS
            .iter()
            .any(|c| c.kind == Kind::Stick && overlaps(&now[c.target], binding))
    };
    let usable: Vec<String> = found
        .iter()
        .filter(|b| c.kind == Kind::Stick || !sticks_are_known || !is_a_stick(b))
        .cloned()
        .collect();
    let Some(first) = usable.first() else {
        return Err(if found.is_empty() {
            Note::Unclear
        } else {
            Note::ThatIsAStick
        });
    };
    // One press can be readable in two ways. The one already in use keeps swaps reversible.
    let in_use = |b: &&String| now.values().any(|v| overlaps(v, b));
    let chosen = match c.kind {
        Kind::Button => usable.iter().find(in_use).unwrap_or(first),
        Kind::Trigger | Kind::Stick => first,
    }
    .clone();
    let same_input = if pressed.is_one_control() {
        usable
    } else {
        vec![chosen.clone()]
    };
    Ok(assign(base, changes, c, &chosen, &same_input))
}

/// Makes a control use this binding, chosen from a list. Empty leaves it with nothing.
#[must_use]
pub fn assign_binding(
    base: &str,
    changes: &Bindings,
    target: &str,
    binding: &str,
) -> Option<(Bindings, Note)> {
    let c = control(target)?;
    if binding.is_empty() {
        let mut now = effective(base, changes);
        now.insert(target.into(), String::new());
        let note = Note::Uses {
            target: target.into(),
            binding: String::new(),
            lost: Vec::new(),
        };
        return Some((difference(base, now), note));
    }
    Input::parse(binding)?;
    Some(assign(base, changes, c, binding, &[binding.to_owned()]))
}

fn assign(
    base: &str,
    changes: &Bindings,
    c: &Control,
    chosen: &str,
    same_input: &[String],
) -> (Bindings, Note) {
    let before = effective(base, changes);
    let mut now = before.clone();
    let partner = take(&mut now, c, chosen, same_input);
    // The other way on the same axis is the opposite direction, so one push sets up both.
    if c.kind == Kind::Stick
        && let Some(Input::Axis(axis, half @ (1 | -1))) = Input::parse(chosen)
        && let Some(opposite) = control(&flipped(c.target))
        && matches!(
            Input::parse(&now[opposite.target]),
            None | Some(Input::Axis(..))
        )
    {
        let other_way = Input::Axis(axis, -half).binding();
        if !overlaps(&now[opposite.target], &other_way) {
            take(
                &mut now,
                opposite,
                &other_way,
                std::slice::from_ref(&other_way),
            );
        }
    }
    let note = match partner {
        Some(with) => Note::Swapped {
            target: c.target.into(),
            with,
        },
        None => Note::Uses {
            target: c.target.into(),
            binding: chosen.into(),
            lost: CONTROLS
                .iter()
                .filter(|c| now[c.target].is_empty() && !before[c.target].is_empty())
                .map(|c| c.target.into())
                .collect(),
        },
    };
    (difference(base, now), note)
}

/// Gives the control its new input. Whoever had it gets the old one in return, if it is of the same
/// sort: a stick direction is no use to a button that lost its input, nor the other way round.
/// Returns who swapped.
fn take(now: &mut Bindings, c: &Control, chosen: &str, same_input: &[String]) -> Option<String> {
    let others: Vec<&Control> = CONTROLS
        .iter()
        .filter(|o| o.target != c.target)
        .filter(|o| same_input.iter().any(|b| overlaps(b, &now[o.target])))
        .collect();
    let old = now
        .insert(c.target.into(), chosen.into())
        .unwrap_or_default();
    let mut swapped = None;
    for other in others {
        let is_partner = swapped.is_none()
            && !old.is_empty()
            && (other.kind == Kind::Stick) == (c.kind == Kind::Stick);
        let gets = if is_partner {
            swapped = Some(other.target.to_owned());
            old.clone()
        } else {
            String::new()
        };
        now.insert(other.target.into(), gets);
    }
    swapped
}

/// Gives one control its original input back, swapping with whichever control has it now.
#[must_use]
pub fn reset(base: &str, changes: &Bindings, target: &str) -> Bindings {
    let original = effective(base, &Bindings::new());
    let mut now = effective(base, changes);
    let Some(c) = control(target) else {
        return changes.clone();
    };
    let wanted = original[target].clone();
    let released = now.get(target).cloned().unwrap_or_default();
    take(&mut now, c, &wanted, std::slice::from_ref(&wanted));
    // Nobody took the released input, so it goes back to whoever lost it.
    if !now.values().any(|v| overlaps(v, &released)) {
        for owner in CONTROLS
            .iter()
            .filter(|o| overlaps(&original[o.target], &released))
        {
            if now[owner.target].is_empty() {
                now.insert(owner.target.into(), original[owner.target].clone());
            }
        }
    }
    difference(base, now)
}

/// What every control uses. All of [`CONTROLS`] are in it, with "" for nothing.
#[must_use]
pub fn effective(base: &str, changes: &Bindings) -> Bindings {
    CONTROLS
        .iter()
        .map(|c| {
            let binding = changes
                .get(c.target)
                .cloned()
                .unwrap_or_else(|| from_layout(base, c));
            (c.target.to_owned(), binding)
        })
        .collect()
}

/// The control that uses this input in the layout.
#[must_use]
pub fn owner(binding: &str, layout: &Bindings) -> Option<&'static Control> {
    CONTROLS
        .iter()
        .find(|c| layout.get(c.target).is_some_and(|b| overlaps(b, binding)))
}

fn from_layout(base: &str, c: &Control) -> String {
    let field = |name: &str| fields(base).find(|(k, _)| *k == name).map(|(_, v)| v);
    if let Some(binding) = field(c.target) {
        return binding.into();
    }
    if c.kind != Kind::Stick {
        return String::new();
    }
    // Layouts name a whole axis; "~" means that it runs the other way.
    let Some(whole) = field(axis_name(c.target)) else {
        return String::new();
    };
    match Input::parse(whole) {
        Some(Input::Axis(axis, 0)) => {
            let positive = c.target.starts_with('+') != whole.ends_with('~');
            Input::Axis(axis, if positive { 1 } else { -1 }).binding()
        }
        _ => String::new(),
    }
}

fn difference(base: &str, now: Bindings) -> Bindings {
    let original = effective(base, &Bindings::new());
    now.into_iter().filter(|(k, v)| original[k] != *v).collect()
}

/// The `key:value` fields after the GUID and name.
fn fields(mapping: &str) -> impl Iterator<Item = (&str, &str)> {
    mapping.split(',').skip(2).filter_map(|f| f.split_once(':'))
}

fn axis_name(target: &str) -> &str {
    target.trim_start_matches(['+', '-'])
}

fn flipped(target: &str) -> String {
    let sign = if target.starts_with('+') { '-' } else { '+' };
    format!("{sign}{}", axis_name(target))
}

/// True if both read the same input. The two halves of one axis are separate inputs.
#[must_use]
pub fn overlaps(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim_end_matches('~'), b.trim_end_matches('~'));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let half = |s: &str| s.starts_with(['+', '-']);
    a == b || (half(a) != half(b) && axis_name(a) == axis_name(b))
}

#[cfg(test)]
mod tests {
    use super::super::capture::RawState;
    use super::*;

    // Axis 4 is an analog L2 that rests at the minimum and also reports button 6. Button 12 is a spare paddle.
    const BASE: &str = "guid,Pad,a:b0,b:b1,x:b2,y:b3,leftshoulder:b4,rightshoulder:b5,lefttrigger:a4,righttrigger:b7,\
                        back:b8,start:b9,dpup:h0.1,leftx:a0,lefty:a1~,rightx:a2,righty:a3,misc1:b12,platform:Windows,";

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
    fn none() -> Bindings {
        Bindings::new()
    }
    fn assign(changes: &Bindings, target: &str, p: &Capture) -> (Bindings, Note) {
        assign_pressed(BASE, changes, target, p, true).unwrap()
    }
    fn press(changes: &Bindings, target: &str, button: usize) -> (Bindings, Note) {
        assign(changes, target, &pressed(&[button], None, 0))
    }
    fn push(changes: &Bindings, target: &str, axis: usize, v: i16) -> (Bindings, Note) {
        assign(changes, target, &pressed(&[], Some((axis, v)), 0))
    }
    fn has(changes: &Bindings, field: &str) -> bool {
        apply(BASE, changes).split(',').any(|f| f == field)
    }
    fn swapped(a: &str, b: &str) -> Note {
        Note::Swapped {
            target: a.into(),
            with: b.into(),
        }
    }

    #[test]
    fn no_changes_leave_the_layout_untouched() {
        assert_eq!(apply(BASE, &none()), BASE);
    }

    #[test]
    fn bindings_are_read_and_written() {
        for b in ["b0", "b13", "a4", "+a1", "-a1", "h0.8"] {
            assert_eq!(Input::parse(b).unwrap().binding(), b);
        }
        for bad in [
            "", "b", "+b1", "h0", "h0.3", "a999", "x1", "b1,a:b2", "-", "ü",
        ] {
            assert_eq!(Input::parse(bad), None, "{bad}");
        }
        assert_eq!(Input::parse("a1~"), Some(Input::Axis(1, 0)));
    }

    #[test]
    fn every_control_is_read_from_the_layout() {
        let e = effective(BASE, &none());
        assert_eq!(e.len(), CONTROLS.len());
        assert_eq!((e["a"].as_str(), e["guide"].as_str()), ("b0", ""));
        assert_eq!((e["-leftx"].as_str(), e["+leftx"].as_str()), ("-a0", "+a0"));
        // Runs the other way.
        assert_eq!((e["-lefty"].as_str(), e["+lefty"].as_str()), ("+a1", "-a1"));
    }

    #[test]
    fn used_button_is_swapped_and_one_reset_undoes_it() {
        let (c, note) = press(&none(), "a", 1);
        assert_eq!(note, swapped("a", "b"));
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
        let (c, _) = assign(&none(), "a", &pressed(&[6], Some((4, 32767)), 0));
        assert!(has(&c, "a:a4") && has(&c, "lefttrigger:b0"));
        assert!(reset(BASE, &c, "lefttrigger").is_empty());
    }

    #[test]
    fn spare_button_is_taken_from_extras() {
        let (c, note) = press(&none(), "a", 12);
        let expected = Note::Uses {
            target: "a".into(),
            binding: "b12".into(),
            lost: vec![],
        };
        assert_eq!(note, expected);
        assert!(has(&c, "a:b12") && !has(&c, "misc1:b12") && c.len() == 1);
    }

    #[test]
    fn unset_control_takes_the_input_and_resetting_returns_it() {
        let (c, note) = press(&none(), "guide", 0);
        assert!(matches!(note, Note::Uses { lost, .. } if lost == ["a"]));
        assert!(!apply(BASE, &c).contains(",a:"));
        assert!(reset(BASE, &c, "guide").is_empty() && reset(BASE, &c, "a").is_empty());
    }

    #[test]
    fn dpad_can_be_used_for_a_button() {
        let (c, _) = assign(&none(), "x", &pressed(&[], None, 1));
        assert!(has(&c, "x:h0.1") && has(&c, "dpup:b2"));
    }

    #[test]
    fn two_buttons_pressed_together_change_only_one_pair() {
        let (c, _) = assign(&none(), "y", &pressed(&[0, 1], None, 0));
        assert_eq!(c.keys().collect::<Vec<_>>(), ["a", "y"]);
    }

    #[test]
    fn a_bumped_stick_is_only_accepted_when_the_layout_is_a_guess() {
        let bump = pressed(&[], Some((2, 32767)), 0);
        let refused = assign_pressed(BASE, &none(), "righttrigger", &bump, true);
        assert_eq!(refused.unwrap_err(), Note::ThatIsAStick);
        // A guess can take a trigger for a stick, and then this is how it is put right.
        let (c, note) = assign_pressed(BASE, &none(), "righttrigger", &bump, false).unwrap();
        assert!(has(&c, "righttrigger:+a2") && has(&c, "-rightx:-a2"));
        // The stick does not get the trigger's button in return.
        assert!(matches!(note, Note::Uses { lost, .. } if lost == ["+rightx"]));
        assert!(!apply(BASE, &c).contains("+rightx:"));
    }

    #[test]
    fn one_push_sets_both_directions_of_a_stick() {
        // The sticks trade places, one axis at a time.
        let (c, note) = push(&none(), "-leftx", 2, i16::MIN);
        assert_eq!(note, swapped("-leftx", "-rightx"));
        for field in ["-leftx:-a2", "+leftx:+a2", "-rightx:-a0", "+rightx:+a0"] {
            assert!(has(&c, field), "{field}");
        }
        assert!(!has(&c, "leftx:a0") && has(&c, "lefty:a1~"));
        // Pushing the other way turns the axis round.
        let (c, _) = push(&none(), "-leftx", 0, 32767);
        assert!(has(&c, "-leftx:+a0") && has(&c, "+leftx:-a0") && c.len() == 2);
        assert!(reset(BASE, &c, "-leftx").is_empty());
    }

    #[test]
    fn a_pad_without_sticks_can_drive_one_with_buttons() {
        let base = "guid,Old pad,a:b0,dpup:h0.1,dpdown:h0.4,platform:Windows,";
        let c = assign_binding(base, &none(), "-lefty", "h0.1").unwrap().0;
        let c = assign_binding(base, &c, "+lefty", "h0.4").unwrap().0;
        let map = apply(base, &c);
        assert!(map.contains("-lefty:h0.1,") && map.contains("+lefty:h0.4,"));
        assert!(!map.contains("dpup")); // an input drives one control
    }

    #[test]
    fn choosing_from_the_list_can_clear_and_refuses_nonsense() {
        let (c, _) = assign_binding(BASE, &none(), "start", "").unwrap();
        assert!(!apply(BASE, &c).contains("start:") && c["start"].is_empty());
        assert!(reset(BASE, &c, "start").is_empty());
        assert!(assign_binding(BASE, &none(), "start", "b1,a:b2").is_none());
        assert!(assign_binding(BASE, &none(), "nothing", "b1").is_none());
        // From the list, a stick is as good as anything else.
        let (c, _) = assign_binding(BASE, &none(), "a", "+a0").unwrap();
        assert!(has(&c, "a:+a0") && has(&c, "-leftx:-a0"));
    }

    /// Whatever the player does, no input drives two controls and everything can be undone.
    #[test]
    fn any_sequence_of_changes_stays_consistent() {
        let inputs = [
            "b0", "b1", "b6", "b7", "b12", "a4", "+a0", "-a0", "+a1", "-a1", "+a2", "-a2", "h0.1",
            "h0.4", "",
        ];
        let mut seed = 7u32;
        let mut pick = |n: usize| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as usize % n
        };
        for _ in 0..200 {
            let mut c = none();
            for _ in 0..pick(8) + 1 {
                let target = CONTROLS[pick(CONTROLS.len())].target;
                c = if pick(4) == 0 {
                    reset(BASE, &c, target)
                } else {
                    assign_binding(BASE, &c, target, inputs[pick(inputs.len())])
                        .unwrap()
                        .0
                };
            }
            let now = effective(BASE, &c);
            for (i, a) in CONTROLS.iter().enumerate() {
                for b in &CONTROLS[i + 1..] {
                    assert!(
                        !overlaps(&now[a.target], &now[b.target]),
                        "{} {} in {c:?}",
                        a.target,
                        b.target
                    );
                }
            }
            // SDL gets exactly what is shown.
            assert_eq!(effective(&apply(BASE, &c), &none()), now, "{c:?}");
            let undone = CONTROLS.iter().fold(c, |c, x| reset(BASE, &c, x.target));
            assert!(undone.is_empty(), "{undone:?}");
        }
    }
}
