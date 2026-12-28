//! Points the linker at the bundled SDL3 library, and packs the helper service into the Windows build.

fn main() {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let windows = std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows";
    let native = format!(
        "{root}/native/{}",
        if windows { "win-x64" } else { "osx-arm64" }
    );
    println!("cargo::rustc-link-search=native={native}");
    println!("cargo::rerun-if-changed={native}");
    println!("cargo::rerun-if-env-changed=RS_HELPER_EXE");
    if windows {
        let packed = format!("{}/helper.exe", std::env::var("OUT_DIR").unwrap());
        if let Ok(helper) = std::env::var("RS_HELPER_EXE") {
            println!("cargo::rerun-if-changed={helper}");
            std::fs::copy(helper, packed).unwrap();
        } else {
            // Enough to check the code; `scripts/windows.sh` builds the real one first.
            std::fs::write(packed, []).unwrap();
        }
    }
    if !windows {
        // The app finds SDL3 and RsHid next to this library; tests use the bundled copies.
        println!("cargo::rustc-link-arg=-Wl,-rpath,@loader_path");
        println!("cargo::rustc-link-arg=-Wl,-rpath,{native}");
    }
}
