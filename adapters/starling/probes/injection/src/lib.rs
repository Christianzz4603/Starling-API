#![allow(missing_docs)]
include!("glue.rs");

use sapi_starling::events::Options;

// The real check: each generated listener has exactly the type Starling's constructor wants.
pub fn slots() -> Vec<mod_points::__private::SlotListener> {
    vec![
        mod_points::listeners::tick_block_entities("sapi", 0, "sapi_tick_block_entities_head", sapi_tick_block_entities_head),
        mod_points::listeners::tick_block_entities_return("sapi", 0, "sapi_tick_block_entities_return", sapi_tick_block_entities_return),
        mod_points::listeners::arena_loaded_return("sapi", 0, "sapi_arena_loaded_return", sapi_arena_loaded_return),
        mod_points::listeners::game_perf_lab_clock("sapi", 0, "sapi_game_perf_lab_clock_head", sapi_game_perf_lab_clock_head),
        mod_points::listeners::amethyst_projectile_hit("sapi", 0, "sapi_amethyst_projectile_hit_head", sapi_amethyst_projectile_hit_head),
    ]
}

pub fn register() -> Result<(), sapi_starling::inject::InjectError> {
    sapi_starling::inject::install(|b| {
        b.on::<TickBlockEntitiesHead>(Options::default(), |e| {
            e.args.cancel = true;
        });
        b.on::<ArenaLoadedReturn>(Options::priority(5), |e| {
            let _ = (&e.host, &mut e.args.result);
        });
        b.on::<GamePerfLabClockHead>(Options::default(), |e| {
            let () = e.host;
            e.args.seconds += 1;
        });
        b.on::<AmethystProjectileHitHead>(Options::default(), |e| {
            e.args.pos[1] += 1;
            e.args.cancel = true;
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listener_the_game_would_call_reaches_a_sapi_closure_and_changes_the_real_record() {
        register().unwrap();
        let mut args = mod_points::GamePerfLabClockArgs::__new(5);
        sapi_game_perf_lab_clock_head(&mut args);
        assert!(args.seconds == 6, "the SAPI closure changed the game's own record");
        let mut pos = mod_points::AmethystProjectileHitArgs::__new([1, 2, 3]);
        assert_eq!(slots().len(), 5);
        // A point whose listener needs a host cannot be called without a game; the none-host
        // point above is the one that can.
        let _ = &mut pos;
        assert!(register().is_err(), "a second install is refused");
    }
}
