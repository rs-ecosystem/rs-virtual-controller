//! Whose work this app is made with. The full list with every licence text is
//! `THIRD_PARTY_NOTICES.md`, which is shipped with the app; this names the parts players may know.

use facet::Facet;
use serde::{Deserialize, Serialize};

pub const SOURCE: &str = "https://github.com/rs-ecosystem/rs-virtual-controller";
/// For copies without the shipped file, such as one that is being developed.
pub const NOTICES: &str =
    "https://github.com/rs-ecosystem/rs-virtual-controller/blob/main/THIRD_PARTY_NOTICES.md";

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Credit {
    pub name: String,
    pub licence: String,
    pub address: String,
}

#[derive(Facet, Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CreditsView {
    /// Inside the app.
    pub included: Vec<Credit>,
    /// Installed by the player.
    pub separate: Vec<Credit>,
    pub source: String,
    pub notices: String,
}

const INCLUDED: [[&str; 3]; 11] = [
    ["Avalonia", "MIT", "https://avaloniaui.net"],
    [
        "SkiaSharp, HarfBuzzSharp",
        "MIT",
        "https://github.com/mono/SkiaSharp",
    ],
    [".NET", "MIT", "https://dot.net"],
    ["SDL", "Zlib", "https://www.libsdl.org"],
    [
        "SDL_GameControllerDB",
        "Zlib",
        "https://github.com/mdqinc/SDL_GameControllerDB",
    ],
    ["Crux", "Apache-2.0", "https://github.com/redbadger/crux"],
    ["BoltFFI", "MIT", "https://github.com/boltffi/boltffi"],
    ["Rust", "MIT / Apache-2.0", "https://www.rust-lang.org"],
    ["Geist", "OFL-1.1", "https://github.com/vercel/geist-font"],
    ["Lucide", "ISC", "https://lucide.dev"],
    [
        "vigem-rust",
        "MIT / Apache-2.0",
        "https://crates.io/crates/vigem-rust",
    ],
];

const ON_WINDOWS: [[&str; 3]; 2] = [
    [
        "ViGEmBus",
        "BSD-3-Clause",
        "https://github.com/nefarius/ViGEmBus",
    ],
    ["HidHide", "MIT", "https://github.com/nefarius/HidHide"],
];
const ON_A_MAC: [[&str; 3]; 1] = [[
    "OpenJoystickDriver",
    "MIT / Apache-2.0",
    "https://openjoystickdriver.net",
]];

pub(super) fn view(windows: bool) -> CreditsView {
    let list = |all: &[[&str; 3]]| {
        all.iter()
            .map(|[name, licence, address]| Credit {
                name: (*name).into(),
                licence: (*licence).into(),
                address: (*address).into(),
            })
            .collect()
    };
    CreditsView {
        // The last one is only in the Windows app.
        included: list(&INCLUDED[..INCLUDED.len() - usize::from(!windows)]),
        separate: list(if windows { &ON_WINDOWS } else { &ON_A_MAC }),
        source: SOURCE.into(),
        notices: NOTICES.into(),
    }
}
