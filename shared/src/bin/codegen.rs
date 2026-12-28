//! Generates the C# types (Event, `ViewModel`, Request, Effect, ...) that the Windows shell uses to
//! talk to the core over the FFI bridge.

use crux_core::type_generation::facet::{Config, TypeRegistry};
use shared::RsApp;

fn main() -> anyhow::Result<()> {
    let out = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("usage: codegen <output directory>"))?;
    let config = Config::builder("RsVirtualController.Types", out).build();
    TypeRegistry::new()
        .register_app::<RsApp>()?
        .build()?
        .csharp(&config)?;
    Ok(())
}
