//! What a Windows device path says about a controller.

/// `XInput` devices already work in every game and are left alone.
#[must_use]
pub fn is_xinput(path: Option<&str>) -> bool {
    path.is_some_and(|p| {
        let p = p.to_ascii_uppercase();
        p.starts_with("XINPUT#") || p.contains("IG_")
    })
}

/// The player slot (0..3) of an `XInput#N` path.
#[must_use]
pub fn xinput_slot(path: Option<&str>) -> Option<u8> {
    let p = path?;
    let (kind, slot) = p.split_once('#')?;
    if !kind.eq_ignore_ascii_case("XInput") {
        return None;
    }
    slot.parse().ok().filter(|s| *s < 4)
}

/// `\\?\HID#VID_x#instance#{class}` -> `HID\VID_X\INSTANCE`, the form `HidHide` uses.
#[must_use]
pub fn instance_id(path: Option<&str>) -> Option<String> {
    let rest = path?
        .strip_prefix(r"\\?\")
        .filter(|p| p.get(..4).is_some_and(|h| h.eq_ignore_ascii_case("HID#")))?;
    // The class GUID is the last part; a Bluetooth path has another GUID earlier.
    let (id, _class) = rest.rsplit_once("#{")?;
    (id.matches('#').count() == 2).then(|| id.replace('#', r"\").to_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bluetooth_path_keeps_its_inner_guid() {
        assert_eq!(
            instance_id(Some(r"\\?\HID#{00001124-0000-1000-8000-00805f9b34fb}_VID&00021949_PID&0402#8&2f3c1b9&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}")).unwrap(),
            r"HID\{00001124-0000-1000-8000-00805F9B34FB}_VID&00021949_PID&0402\8&2F3C1B9&0&0000"
        );
    }

    #[test]
    fn unusable_paths_are_rejected() {
        for p in [None, Some("XInput#0"), Some(r"\\?\HID#VID_1")] {
            assert_eq!(instance_id(p), None);
        }
    }

    #[test]
    fn xinput_devices_are_recognised() {
        for (path, xinput, slot) in [
            (Some("XInput#2"), true, Some(2)),
            (Some(r"\\?\HID#VID_045E&PID_028E&IG_00#7&1#{x}"), true, None),
            (Some(r"\\?\HID#VID_0079&PID_0006#7&1#{x}"), false, None),
            (None, false, None),
        ] {
            assert_eq!(
                (is_xinput(path), xinput_slot(path)),
                (xinput, slot),
                "{path:?}"
            );
        }
    }
}
