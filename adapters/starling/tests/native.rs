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
        // A collect hook whose output is a plain value: lent as a mutable borrow, written back.
        b.on::<sapi_hooks::EntityTickListened>(Options::default(), |e| {
            let _: &mut bool = &mut *e.listened;
            *e.listened = true;
        });
        // Collect hooks whose output is the game's own place.
        b.on::<sapi_hooks::LootDrops>(Options::default(), |e| {
            let _: &mut Vec<::mod_api::item::item_stack::ItemStack> = &mut *e.drops;
            e.drops.clear();
        });
        b.on::<sapi_hooks::PlayerNameFormat>(Options::default(), |e| {
            let _: &::mod_api::text::Text = e.username;
            let _: &mut ::mod_api::text::Text = &mut *e.displayname;
        });
        // Replace hooks: the listener sets `answer`, which is the game method's return.
        b.on::<sapi_hooks::CanEat>(Options::default(), |e| {
            let _: &mut Option<bool> = &mut e.answer;
            e.answer = Some(false);
        });
        b.on::<sapi_hooks::Zoom>(Options::default(), |e| {
            let _: &mut Option<::mod_api::Zoom> = &mut e.answer;
        });
        b.on::<sapi_hooks::PrepareItemCraft>(Options::default(), |e| {
            let _: &mut Option<::mod_api::item::item_stack::ItemStack> = &mut e.answer;
        });
        // A hook whose host is the side enum, passed by value, and one whose host is the
        // registration context, a shared reference to a game type.
        b.on::<sapi_hooks::AddPackFinders>(Options::default(), |e| {
            let _: &::mod_api::HostSide<'_> = &e.host;
        });
        b.on::<sapi_hooks::BakeModelLoader>(Options::default(), |e| {
            let _: &::mod_api::RegistrationContext = e.host;
            let _: &mut Vec<::mod_api::ModelLoaderQuad> = &mut *e.quads;
        });
    })
    .expect("first install");
}

sapi_starling::mod_entry!(
    init,
    hooks: [
        block_fade, crop_grow_pre, entity_place, add_attribute_tooltips, client_resources_reloaded,
        entity_tick_listened, loot_drops, player_name_format, can_eat, zoom, prepare_item_craft,
        add_pack_finders, bake_model_loader
    ]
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
