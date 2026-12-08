//! Generates this crate's hook code from `spec/portable-hooks.json` (hooks both games export with
//! plain values) and `spec/starling-native-hooks.json` (hooks that pass Starling's own types).

use std::path::{Path, PathBuf};

fn read(path: &Path) -> String {
    println!("cargo:rerun-if-changed={}", path.display());
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let spec_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec");
    let spec = sapi_surface::portable::Spec::from_text(&read(&spec_dir.join("portable-hooks.json")))
        .unwrap_or_else(|e| panic!("{e}"));
    let native = sapi_surface::native::NativeSpec::from_text(&read(&spec_dir.join("starling-native-hooks.json")))
        .unwrap_or_else(|e| panic!("{e}"));
    let portable = spec.portable();
    let note = format!(
        "Source: hooks exported identically by {} and {}, and {}'s native hooks.",
        spec.a, spec.b, native.game
    );
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let game = sapi_surface::generate::STARLING;
    std::fs::write(
        out.join("hook_macros.rs"),
        sapi_surface::generate::adapter_macros_native(&portable, &native.hooks, game, &note),
    )
    .expect("write hook_macros.rs");
    std::fs::write(
        out.join("all_hooks.rs"),
        sapi_surface::generate::all_hooks_test_native(&portable, &native.hooks, game, &note),
    )
    .expect("write all_hooks.rs");
}
