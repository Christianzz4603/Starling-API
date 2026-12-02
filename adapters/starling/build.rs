//! Generates this crate's hook code from `spec/portable-hooks.json`.

use std::path::{Path, PathBuf};

fn main() {
    let spec_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/portable-hooks.json");
    println!("cargo:rerun-if-changed={}", spec_path.display());
    println!("cargo:rerun-if-changed=build.rs");
    let text = std::fs::read_to_string(&spec_path).unwrap_or_else(|e| panic!("{}: {e}", spec_path.display()));
    let spec = sapi_surface::portable::Spec::from_text(&text).unwrap_or_else(|e| panic!("{e}"));
    let portable = spec.portable();
    let note = format!("Source: hooks exported identically by {} and {}.", spec.a, spec.b);
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let game = sapi_surface::generate::STARLING;
    std::fs::write(out.join("hook_macros.rs"), sapi_surface::generate::adapter_macros(&portable, game, &note)).expect("write hook_macros.rs");
    std::fs::write(out.join("all_hooks.rs"), sapi_surface::generate::all_hooks_test(&portable, game, &note)).expect("write all_hooks.rs");
}
