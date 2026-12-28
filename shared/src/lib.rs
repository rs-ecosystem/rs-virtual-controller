//! Rs Virtual Controller's core: makes D-Input controllers work as Xbox controllers in every game.

mod app;
pub mod domain;
pub mod engine;
pub mod ffi;
pub mod handler;
pub mod i18n;
pub mod platform;

pub use app::*;
pub use crux_core::Core;

boltffi::scaffolding!();
