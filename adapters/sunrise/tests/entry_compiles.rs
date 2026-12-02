//! `mod_entry!` must expand to a valid `impl Hooks` against the real Sunrise mod API.
#![allow(missing_docs)] // the SDK's `sunrise_mod` attribute generates an undocumented fn

use sapi_sunrise::events::lifecycle::LifecycleBuilder;
use sapi_sunrise::events::Options;

fn init(sapi: &mut LifecycleBuilder) {
    sapi.on_client_tick_start(Options::default(), |_| {});
    sapi.on_player_joined(Options::priority(5), |event| {
        let _ = (event.player, event.name);
    });
    sapi.hooks.on_animal_tame(Options::default(), |event| {
        let _ = (event.input.entity, event.input.kind);
        event.cancelled = true;
    });
}

sapi_sunrise::mod_entry!(init, hooks: [client_tick_pre, player_logged_in, animal_tame]);

fn assert_hooks<T: ::mod_api::Hooks>() {}

#[test]
fn the_generated_mod_implements_hooks() {
    assert_hooks::<SapiMod>();
}
