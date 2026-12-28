//! Game controllers as Windows devices, shared by the app and its helper service.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

/// The helper's service name.
pub const SERVICE_NAME: &str = "RsVirtualControllerHelper";
/// Raised when the helper changes, so an older one is replaced.
pub const HELPER_VERSION: u32 = 1;

/// How long a controller stays away when it is replugged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Just long enough for programs to notice.
    Brief,
    /// Until a virtual controller has taken the player slot that became free.
    UntilSlotTaken,
}

impl Hold {
    #[must_use]
    pub fn argument(self) -> &'static str {
        match self {
            Self::Brief => "brief",
            Self::UntilSlotTaken => "slot",
        }
    }
    #[must_use]
    pub fn from_argument(argument: &str) -> Option<Self> {
        [Self::Brief, Self::UntilSlotTaken]
            .into_iter()
            .find(|h| h.argument() == argument)
    }
}

/// The ring of light on an Xbox controller shows its player: 2 to 5 while blinking, 6 to 9 while steady.
#[must_use]
pub fn slot_from_led(led: u8) -> Option<u8> {
    match led {
        2..=5 => Some(led - 2),
        6..=9 => Some(led - 6),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_is_read_from_the_ring_of_light() {
        let slots: Vec<_> = (0..=10).map(slot_from_led).collect();
        let (none, s) = (None, Some);
        assert_eq!(
            slots,
            [
                none,
                none,
                s(0),
                s(1),
                s(2),
                s(3),
                s(0),
                s(1),
                s(2),
                s(3),
                none
            ]
        );
    }

    #[test]
    fn hold_survives_the_trip_to_the_helper() {
        for hold in [Hold::Brief, Hold::UntilSlotTaken] {
            assert_eq!(Hold::from_argument(hold.argument()), Some(hold));
        }
        assert_eq!(Hold::from_argument("anything"), None);
    }
}
