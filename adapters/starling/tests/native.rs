#![allow(missing_docs)]
//! Listeners for native hooks see the game's own types, and listeners install once.

use sapi_starling::events::lifecycle::LifecycleBuilder;
use sapi_starling::events::Options;
use sapi_starling::native::InjectError;

fn init(_: &mut LifecycleBuilder) {
    sapi_starling::native::install(|b| {
        // A cancel hook with game types by value, and the flag.
        b.on::<sapi_hooks::BlockFade>(Options::default(), |e| {
            let _: ::mod_api::BlockState = e.from;
            let _: ::mod_api::BlockState = e.to;
            let _: ::mod_api::LevelDimension = e.dimension;
            e.cancelled = true;
        });
        // A `&mut` the game reads back.
        b.on::<sapi_hooks::CropGrowPre>(Options::priority(5), |e| {
            let _: ::mod_api::BlockState = e.state;
            let _: &mut ::mod_api::TriState = &mut *e.result;
        });
        // A value that is not `Copy` arrives by reference.
        b.on::<sapi_hooks::EntityPlace>(Options::default(), |e| {
            let _: &::mod_api::Placement = e.placement;
            e.cancelled = false;
        });
        // A `&mut Vec` and a reference to a game item type.
        b.on::<sapi_hooks::AddAttributeTooltips>(Options::default(), |e| {
            let _: &::mod_api::item::item_stack::ItemStack = e.stack;
            e.lines.clear();
        });
        // No arguments.
        b.on::<sapi_hooks::ClientResourcesReloaded>(Options::default(), |_| {});
    })
    .expect("first install");
}

sapi_starling::mod_entry!(
    init,
    hooks: [block_fade, crop_grow_pre, entity_place, add_attribute_tooltips, client_resources_reloaded]
);

fn assert_hooks<T: ::mod_api::Hooks>() {}

#[test]
fn listeners_type_check_against_the_games_sdk_and_install_once() {
    assert_hooks::<SapiMod>();
    init(&mut LifecycleBuilder::new());
    let again = sapi_starling::native::install(|b| {
        b.on::<sapi_hooks::BlockFade>(Options::default(), |_| {});
    });
    assert_eq!(again, Err(InjectError::AlreadyInstalled("block_fade")));
}
