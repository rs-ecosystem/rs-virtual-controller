//! Points the linker at the bundled SDL3 library.

fn main() {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let windows = std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows";
    let native = format!(
        "{root}/native/{}",
        if windows { "win-x64" } else { "osx-arm64" }
    );
    println!("cargo::rustc-link-search=native={native}");
    println!("cargo::rerun-if-changed={native}");
    if !windows {
        // The app finds SDL3 next to this library; tests use the bundled copy.
        println!("cargo::rustc-link-arg=-Wl,-rpath,@loader_path");
        println!("cargo::rustc-link-arg=-Wl,-rpath,{native}");
    }
}
