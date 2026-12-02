#![allow(missing_docs)] // the SDK's `horizon_mod` attribute generates an undocumented fn
//! `mod_entry!` must expand to a valid `impl Hooks` against the real Starling v0.9.0 mod API.

use sapi_starling::events::lifecycle::LifecycleBuilder;
use sapi_starling::events::Options;

fn init(sapi: &mut LifecycleBuilder) {
    sapi.on_client_tick_start(Options::default(), |_| {});
    sapi.on_player_joined(Options::priority(5), |event| {
        let _ = (event.player, event.name);
    });
}

sapi_starling::mod_entry!(init);

fn assert_hooks<T: ::mod_api::Hooks>() {}

#[test]
fn the_generated_mod_implements_hooks() {
    assert_hooks::<SapiMod>();
}
