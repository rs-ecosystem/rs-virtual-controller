//! The interface used by the shell.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crux_core::Core;
use crux_core::bridge::{Bridge, EffectId};

use crate::app::RsApp;
use crate::engine::Engine;
use crate::engine::instance::SingleInstance;
use crate::{handler, platform};

/// Call first, from the process's main thread. Returns true if this process should run the app:
/// false when it was started for crash clean-up (now done) or another copy is already running.
#[boltffi::export]
#[must_use]
pub fn begin(args: Vec<String>, data_dir: String) -> bool {
    if platform::run_maintenance(&args, Path::new(&data_dir)) {
        return false;
    }
    // The copy that started this one gives the controllers back before it ends.
    let patience = if args.iter().any(|a| a == "--relaunched") {
        Duration::from_secs(30)
    } else {
        Duration::ZERO
    };
    let instance = SingleInstance::new(platform::INSTANCE_NAME);
    let Some(ownership) = instance.try_start(patience) else {
        return false;
    };
    // Held until the process ends, when the system releases it.
    std::mem::forget(ownership);
    true
}

/// True if the arguments ask for a background job, so a second start is not one by the player.
#[boltffi::export]
#[must_use]
pub fn is_maintenance(args: Vec<String>) -> bool {
    args.first().is_some_and(|a| {
        matches!(
            a.as_str(),
            "--guard" | "--restore" | "--uninstall" | "--install-helper" | "--remove-helper"
        )
    })
}

#[boltffi::export]
pub struct CoreFfi {
    core: Bridge<RsApp>,
    engine: Mutex<Engine>,
}

#[boltffi::export]
impl CoreFfi {
    /// Creates the core and starts watching controllers. Settings live in `data_dir`.
    #[must_use]
    pub fn new(data_dir: String) -> Self {
        let engine = Engine::for_this_pc(&PathBuf::from(data_dir));
        #[cfg(debug_assertions)]
        if std::env::var_os("RS_VIRTUAL_CONTROLLER_DEMO").is_some() {
            crate::engine::demo::run_moving_pad();
        }
        Self {
            core: Bridge::new(Core::new()),
            engine: Mutex::new(engine),
        }
    }

    /// Send an event to the app and return the effects.
    /// # Panics
    /// If the event cannot be deserialized.
    #[must_use]
    pub fn update(&self, data: &[u8]) -> Vec<u8> {
        let mut effects = Vec::new();
        match self.core.update(data, &mut effects) {
            Ok(()) => effects,
            Err(e) => panic!("{e}"),
        }
    }

    /// Resolve an effect and return the effects.
    /// # Panics
    /// If the `data` cannot be deserialized or the `id` is invalid.
    #[must_use]
    pub fn resolve(&self, id: u32, data: &[u8]) -> Vec<u8> {
        let mut effects = Vec::new();
        match self.core.resolve(EffectId(id), data, &mut effects) {
            Ok(()) => effects,
            Err(e) => panic!("{e}"),
        }
    }

    /// Get the current `ViewModel`.
    /// # Panics
    /// If the view cannot be serialized.
    #[must_use]
    pub fn view(&self) -> Vec<u8> {
        let mut view = Vec::new();
        match self.core.view(&mut view) {
            Ok(()) => view,
            Err(e) => panic!("{e}"),
        }
    }

    /// Executes an `Engine` effect. `data` is `EngineRequest.payload`; the returned bytes are the
    /// `EngineReply.payload` to resolve the effect with. Blocking: call it off the UI thread.
    #[must_use]
    pub fn handle_engine(&self, data: &[u8]) -> Vec<u8> {
        handler::respond(
            &self.engine.lock().unwrap_or_else(PoisonError::into_inner),
            data,
        )
        .payload
    }

    /// Unplugs every virtual controller and gives the originals back. Call before the app exits.
    pub fn shutdown(&self) {
        self.engine
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .stop();
    }
}
