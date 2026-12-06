//! Injection points: the engine functions a mod can listen at, beyond the hooks the game names.
//!
//! Starling's staging pass (`horizon-stage`) reads the game's source and writes `points.json`, one
//! entry per engine function that can carry an API listener. A mod listens at one with an
//! `[[inject]]` row in its `horizon-mod.toml`. This module reads that catalog, groups the points
//! into SAPI's domains, checks a mod's requests against what the catalog really allows, and writes
//! the rows.
//!
//! Nothing here is invented: every name, target and rule comes from the catalog or from the rules
//! Starling's own `horizon-mod-point-emit` applies. The catalog belongs to one exact game build,
//! so the rows are only as good as the `points.json` they were checked against.

use std::collections::HashMap;
use std::fmt;

use serde::Deserialize;

/// What a listener at a point may do with the function's return value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Returns {
    /// A head listener may cancel; the function then returns at once.
    Cancel,
    /// The return is a value the API carries: a listener may set or change it.
    Result,
    /// The return has no API form: listeners can neither stop the function nor see its value.
    None,
}

/// One injection point, as the game's `points.json` lists it.
#[derive(Clone, Debug, Deserialize)]
pub struct Point {
    /// The point's name, unique in a catalog.
    pub name: String,
    /// The function, as an `[[inject]]` row's `at` names it.
    pub target: String,
    /// The listener's host: `both`, `host`, or `none` off the game object.
    pub host: String,
    /// What listeners may do with the return.
    pub returns: Returns,
    /// The function's return type as written.
    #[serde(default)]
    pub return_ty: Option<String>,
    /// Whether a listener can run after the body.
    pub at_return: bool,
    /// Why the API refuses listeners here, when it does: the first parameter with no API type.
    #[serde(default)]
    pub api_refusal: Option<String>,
    /// The parameters listeners receive, as `(name, type)`.
    #[serde(default)]
    pub args: Vec<(String, String)>,
}

/// Where in the function a listener runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Before the body.
    Head,
    /// After the body.
    Return,
    /// Instead of the body.
    Replace,
}

impl Kind {
    /// The kind as an `[[inject]]` row spells it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Head => "head",
            Kind::Return => "return",
            Kind::Replace => "replace",
        }
    }
}

/// A point catalog that could not be read, or a request it cannot satisfy.
#[derive(Debug, PartialEq, Eq)]
pub enum InjectError {
    /// The catalog is not a `points.json`.
    Catalog(String),
    /// A request is not `name` or `name:kind`.
    Request(String),
    /// The catalog has no point of that name.
    UnknownPoint(String),
    /// The API refuses listeners at the point.
    Refused {
        /// The point's name.
        name: String,
        /// The catalog's reason.
        why: String,
    },
    /// The point has no place after the body.
    NoReturnPlace(String),
    /// A replacement would have to produce a value the API cannot carry.
    NotReplaceable {
        /// The point's name.
        name: String,
        /// The function's return type.
        return_ty: String,
    },
    /// The same point and kind was requested twice.
    Duplicate(String),
    /// SAPI has no event for a `replace` listener, which must return the function's outcome.
    NoGlue(String),
}

impl fmt::Display for InjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Catalog(why) => write!(f, "not a points.json: {why}"),
            Self::Request(text) => write!(f, "`{text}` is not `name` or `name:head|return|replace`"),
            Self::UnknownPoint(name) => write!(f, "no injection point named `{name}` in this catalog"),
            Self::Refused { name, why } => write!(f, "`{name}` takes no API listener: {why}"),
            Self::NoReturnPlace(name) => write!(f, "`{name}` has no place after its body, so no `return` listener"),
            Self::NotReplaceable { name, return_ty } => {
                write!(f, "`{name}` cannot be replaced: its return type `{return_ty}` has no API form")
            }
            Self::Duplicate(id) => write!(f, "`{id}` was requested twice"),
            Self::NoGlue(name) => write!(f, "`{name}:replace` has no SAPI event: a replace listener returns the function's outcome, which a shared event cannot"),
        }
    }
}

impl std::error::Error for InjectError {}

/// Every point of one game build.
#[derive(Debug)]
pub struct Catalog {
    points: Vec<Point>,
    by_name: HashMap<String, usize>,
}

impl Catalog {
    /// Reads a `points.json`.
    ///
    /// # Errors
    /// [`InjectError::Catalog`] when the text is not a point catalog.
    pub fn parse(json: &str) -> Result<Self, InjectError> {
        #[derive(Deserialize)]
        struct File {
            points: Vec<Point>,
        }
        let File { points } =
            serde_json::from_str(json).map_err(|e| InjectError::Catalog(e.to_string()))?;
        let by_name = points
            .iter()
            .enumerate()
            .map(|(i, p)| (p.name.clone(), i))
            .collect();
        Ok(Self { points, by_name })
    }

    /// Every point, API-listenable or not.
    #[must_use]
    pub fn all(&self) -> &[Point] {
        &self.points
    }

    /// The points the API takes listeners at.
    pub fn listenable(&self) -> impl Iterator<Item = &Point> {
        self.points.iter().filter(|p| p.api_refusal.is_none())
    }

    /// The point called `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Point> {
        self.by_name.get(name).map(|i| &self.points[*i])
    }

    /// How many listenable points each domain has, most first, then by name.
    #[must_use]
    pub fn domain_counts(&self) -> Vec<(&'static str, usize)> {
        let mut counts: HashMap<&'static str, usize> = HashMap::new();
        for point in self.listenable() {
            *counts.entry(point_domain(&point.target)).or_default() += 1;
        }
        let mut counts: Vec<_> = counts.into_iter().collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        counts
    }
}

/// One request: a point and where in it to listen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The point's name.
    pub name: String,
    /// Where the listener runs.
    pub kind: Kind,
}

impl Request {
    /// Reads `name` (a head listener) or `name:head`, `name:return`, `name:replace`.
    ///
    /// # Errors
    /// [`InjectError::Request`] for any other text.
    pub fn parse(text: &str) -> Result<Self, InjectError> {
        let bad = || InjectError::Request(text.to_owned());
        let (name, kind) = match text.split_once(':') {
            None => (text, Kind::Head),
            Some((name, "head")) => (name, Kind::Head),
            Some((name, "return")) => (name, Kind::Return),
            Some((name, "replace")) => (name, Kind::Replace),
            Some(_) => return Err(bad()),
        };
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(bad());
        }
        Ok(Self {
            name: name.to_owned(),
            kind,
        })
    }
}

/// A checked request: the row a mod's manifest needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The row's `id`, unique in a mod: `sapi_<point>_<kind>`.
    pub id: String,
    /// The function's path.
    pub at: String,
    /// Where the listener runs.
    pub kind: Kind,
    /// The listener function's name, which the mod must define.
    pub with: String,
    /// The record type the listener receives, in `mod_points`.
    pub record: String,
}

impl Row {
    /// The row as TOML for a `horizon-mod.toml`.
    ///
    /// No `hash` is written: a row without one follows the catalog of the game build the mod is
    /// compiled against, which is the behaviour Starling documents for an absent pin.
    #[must_use]
    pub fn toml(&self) -> String {
        format!(
            "[[inject]]\nid = \"{}\"\nat = \"{}\"\nkind = \"{}\"\nwith = \"{}\"\n",
            self.id,
            self.at,
            self.kind.as_str(),
            self.with
        )
    }
}

/// Checks each request against the catalog by the rules Starling applies when it builds a mod.
///
/// # Errors
/// The first request the catalog cannot satisfy.
pub fn select(catalog: &Catalog, requests: &[Request]) -> Result<Vec<Row>, InjectError> {
    let mut rows: Vec<Row> = Vec::with_capacity(requests.len());
    for request in requests {
        let point = catalog
            .get(&request.name)
            .ok_or_else(|| InjectError::UnknownPoint(request.name.clone()))?;
        if let Some(why) = &point.api_refusal {
            return Err(InjectError::Refused {
                name: point.name.clone(),
                why: why.clone(),
            });
        }
        if request.kind == Kind::Return && !point.at_return {
            return Err(InjectError::NoReturnPlace(point.name.clone()));
        }
        if request.kind == Kind::Replace && !replaceable(point) {
            return Err(InjectError::NotReplaceable {
                name: point.name.clone(),
                return_ty: point
                    .return_ty
                    .clone()
                    .unwrap_or_else(|| "its return type".to_owned()),
            });
        }
        let id = format!("sapi_{}_{}", point.name, request.kind.as_str());
        if rows.iter().any(|row| row.id == id) {
            return Err(InjectError::Duplicate(id));
        }
        rows.push(Row {
            with: id.clone(),
            id,
            at: point.target.clone(),
            kind: request.kind,
            record: record_name(&point.name),
        });
    }
    Ok(rows)
}

/// The Rust source that gives a mod the listener functions its `[[inject]]` rows name, and a typed
/// SAPI event for each, as calls of `sapi_starling::inject_point!`.
///
/// The requests are checked exactly as [`select`] checks them, and `replace` is refused with
/// [`InjectError::NoGlue`]: a replace listener must return the function's outcome, which an event
/// shared by several listeners cannot do. Include the result in the mod crate, at its root, so the
/// listener names the rows give resolve.
///
/// # Errors
/// The first request the catalog cannot satisfy.
pub fn glue(catalog: &Catalog, requests: &[Request]) -> Result<String, InjectError> {
    if let Some(request) = requests.iter().find(|r| r.kind == Kind::Replace) {
        return Err(InjectError::NoGlue(request.name.clone()));
    }
    let rows = select(catalog, requests)?;
    let mut out = String::from(
        "// Generated by `sapi-surface inject-glue`. Include at the root of the mod crate.\n",
    );
    for (request, row) in requests.iter().zip(&rows) {
        let Some(point) = catalog.get(&request.name) else {
            continue;
        };
        let base = row.record.strip_suffix("Args").unwrap_or(&row.record);
        let marker = format!(
            "{base}{}",
            if row.kind == Kind::Head {
                "Head"
            } else {
                "Return"
            }
        );
        out.push_str(&format!(
            "\n::sapi_starling::inject_point! {{\n    marker: {marker},\n    args: ::mod_points::{},\n    listener: {},\n    name: \"{}\",\n    host: {},\n}}\n",
            row.record, row.with, point.name, point.host
        ));
    }
    Ok(out)
}

/// Whether a `replace` listener can produce the function's outcome: it returns `()` (the cancel
/// is forced) or a value the API carries. `Result<(), E>` and values with no API form cannot.
fn replaceable(point: &Point) -> bool {
    match point.returns {
        Returns::Result => true,
        Returns::Cancel => point.return_ty.as_deref() == Some("()"),
        Returns::None => false,
    }
}

/// The record's type name: the point's name in camel case, then `Args`.
fn record_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for part in name.split('_').filter(|p| !p.is_empty()) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out.push_str("Args");
    out
}

/// The module a point's function is in: the first path segment under `horizon_client::game`, or
/// the crate for a function in another crate. A method on `Game` directly is `game`.
fn module_of(target: &str) -> &str {
    let mut parts = target.split("::");
    let krate = parts.next().unwrap_or_default();
    if krate != "horizon_client" {
        return krate;
    }
    match parts.next() {
        Some("game") => match parts.next() {
            Some(m) if m.starts_with("Game<") => "game",
            Some(m) => m,
            None => "game",
        },
        Some(m) => m,
        None => krate,
    }
}

/// The SAPI domain a point's function most likely belongs to, by the module it is in.
///
/// A naming heuristic for coverage reports and for finding points, ordered so the first matching
/// rule wins. It never decides behaviour; a module no rule matches is `other`, and the report
/// shows how many.
#[must_use]
pub fn point_domain(target: &str) -> &'static str {
    // Each rule: a module-name prefix or the whole name, written `name` (exact) or `name*` (prefix).
    const RULES: &[(&[&str], &str)] = &[
        (
            &[
                "game_tests",
                "*_fixture",
                "*_harness",
                "repro",
                "replay",
                "test_*",
                "native_bots",
                "agent*",
                "blockctl",
                "control",
                "ui_control",
                "launch_api",
                "registration_capability_coverage",
                "native_*_fixture",
            ],
            "tooling",
        ),
        (
            &[
                "native_server*",
                "native_hooks",
                "native_lifecycle",
                "server_lifecycle",
                "execution_role",
                "events",
                "startup_progress",
                "native_client_session",
                "native_disconnect",
                "native_client_services",
                "setup",
                "native_compat",
                "native_components",
                "api_values",
                "attachment_*",
                "imports",
                "points",
                "general",
                "Dim",
                "native_namespaced_id",
                "native_text_*",
                "native_game_rules_read",
                "legacy_rules",
                "native_scene",
                "names",
                "ahead",
                "split",
                "horizon_client_lib",
                "native_ticks",
                "native_configs",
                "scheduled_tasks",
                "published_loops",
                "native_tags",
                "native_datafix",
                "native_console",
                "early_game_rules",
                "native_effect_category",
            ],
            "engine",
        ),
        (
            &[
                "horizon_client_render",
                "horizon_mod_render",
                "render_*",
                "hud_render",
                "item_draw",
                "screen_backgrounds",
                "frame_geometry",
                "fov",
                "perspective",
                "dynamic_light*",
                "shader_packs",
                "native_shaders",
                "native_*draw*",
                "native_*render*",
                "native_visuals",
                "native_fluid_render",
                "particle_culling",
                "occlusion_culling",
                "entity_culling",
                "view_pass",
                "draw_boundary",
                "block_entity_anims",
                "trial_visuals",
                "own_skin",
                "cosmetics",
                "native_biome_colors",
                "native_block_sprites",
                "native_custom_geometry",
                "wind",
                "block_particles",
                "level_particles",
                "item_particles",
                "native_client_particles*",
                "lan_particles",
                "remote_mob_particles",
                "client_cracks",
                "pick_view_vector",
                "view_vector",
                "facing_offset",
                "clip_start_source",
                "native_special_renderers",
                "initial_client_models",
                "random_textures",
                "debug_renderers",
                "debug_lines",
            ],
            "render",
        ),
        (
            &[
                "horizon_client_input",
                "touch",
                "pad*",
                "play_input",
                "play_keys",
                "input_*",
                "key_focus",
                "pointer_capture",
                "ime",
                "clipboard",
                "native_key_mappings",
                "native_mapping_presses",
                "debug_keys",
                "quick_actions",
                "inventory_input",
                "key_codes",
                "prediction",
            ],
            "input",
        ),
        (
            &[
                "perf*",
                "profile_*",
                "tick_profile",
                "hot_paths",
                "memory",
                "diagnostics",
                "native_tick_time",
                "ordered_tick",
                "headless",
                "frame_autotune",
                "upload_pace",
                "screenshot_*",
            ],
            "performance",
        ),
        (
            &[
                "commands",
                "command_*",
                "functions",
                "native_command_reads",
                "native_entity_commands",
                "tempban",
                "tick_script",
            ],
            "commands",
        ),
        (
            &[
                "remote",
                "remote_*",
                "lan",
                "lan_*",
                "dedicated*",
                "integrated",
                "payload_transport",
                "old_mod_net",
                "native_net",
                "native_book_net",
                "server_links",
                "swing_packet",
                "server_travel",
            ],
            "network",
        ),
        (
            &[
                "music",
                "jukebox",
                "level_sounds",
                "mob_sounds",
                "entity_sounds",
                "native_*sounds",
                "narrator",
                "subtitle*",
                "client_ambient",
            ],
            "audio",
        ),
        (
            &[
                "screens",
                "screen_*",
                "*_screen",
                "chat*",
                "hud_*",
                "creative_*",
                "advancements*",
                "books",
                "native_book_*",
                "sign_edit",
                "dialogs",
                "bossbars",
                "native_boss_bar_refs",
                "titles",
                "stats_screen",
                "mount_menu",
                "startup_menu",
                "loading_screen",
                "options",
                "native_panel*",
                "native_client_screens",
                "locator_bar",
                "social",
                "tutorial",
                "gamemode_switcher",
                "inventory_slots",
                "menu_clicks",
                "native_menu*",
                "extras",
                "studio",
                "window_handler",
                "win",
                "code_of_conduct",
                "tab_list",
                "debug_options",
                "stack_attribute_tooltip",
                "loading_window",
                "launch_options",
                "developer_launch",
                "focused_text_field",
                "native_gui_entity",
            ],
            "ui",
        ),
        (
            &[
                "recipe_book",
                "native_recipe*",
                "native_data_maps",
                "native_datapack_refs",
                "mods",
                "mod_*",
                "packs",
                "pack_finders",
                "load_conditions",
                "world_content",
                "server_packs",
                "client_reload",
                "server_reload",
                "data_map_files",
                "native_config_files",
                "scoreboard",
                "stats",
                "native_custom_stats",
                "native_criteria",
                "resource_load",
                "native_resources",
                "resource_tables",
                "resource_loader",
                "skin_models",
                "neoforge_*",
            ],
            "data",
        ),
        (
            &[
                "item_use",
                "hand",
                "combat",
                "melee",
                "mace",
                "spear*",
                "trident",
                "shield",
                "potions",
                "fishing",
                "crossbow",
                "consume",
                "using_item",
                "enchant_effects",
                "native_player_*",
                "game_mode",
                "native_mob_goals",
                "native_goal_ticks",
                "native_mob_navigation",
                "trading",
                "special_attacks",
                "player_*",
                "original_player",
                "held_items",
                "item_abilities",
                "item_actions",
                "item_durability",
                "equip_answers",
                "pvp",
                "pick_entity",
                "deflect",
                "totem",
                "native_claimed_items",
                "native_item_*",
                "native_give_stack",
                "bundles",
                "native_cooldowns",
                "native_living_blocking",
                "native_quick_move",
                "mob_gear",
                "mob_looting",
                "native_death_weapon",
                "spectator",
                "wake_time",
                "tick_sleep_timer",
                "pickups",
                "use_hand",
                "item_areas",
                "item_entity_spawn",
                "equipment_modifier_applies",
                "armor_slot",
                "durability_damage",
                "native_hotbar_slot",
                "native_inventories",
                "loot_rolls",
                "durability",
                "inventory_tick",
                "container_layout",
                "respawn_position",
                "move_gate",
                "part_shearing",
            ],
            "behaviors",
        ),
        (
            &[
                "creatures",
                "dragon",
                "wither",
                "villagers",
                "piglins",
                "golems",
                "copper_golems",
                "allays",
                "creaking",
                "boats",
                "boat_*",
                "minecarts",
                "cart_rails",
                "mounts",
                "passengers",
                "boarding",
                "leads",
                "natural_spawning",
                "initial_spawn",
                "custom_spawners",
                "spawner",
                "cat_spawner",
                "raids",
                "native_raid_refs",
                "native_mob_*",
                "native_living_*",
                "native_entity_*",
                "native_unspawned_mob",
                "native_*_refs",
                "entity",
                "entity_*",
                "armor_stands",
                "frames",
                "paintings",
                "item_entities",
                "fangs",
                "ghasts",
                "llamas",
                "foxes",
                "pandas",
                "nautili",
                "sniffers",
                "breezes",
                "enderman",
                "shoulders",
                "sulfur_cubes",
                "zombie_villagers",
                "wandering_trader",
                "ominous_item_spawner",
                "vehicle_teleport",
                "fireworks",
                "tnt",
                "text_displays",
                "seats",
                "native_hanging",
                "native_instance_groups",
                "native_passage*",
                "villager_professions",
                "finalize_spawn",
                "projectile_spawned",
                "activity",
                "glowing",
                "machine_entities",
                "native_mobs",
                "native_entities",
                "living_attributes",
                "mob_blocks",
                "mob_index",
                "native_projectiles",
                "native_mounts",
                "villager_client",
                "zombie_reinforcements",
                "sheep_dye",
                "projectile_spawned_validation",
                "extinguish",
                "trial_spawner",
                "client_targeting",
            ],
            "mobs",
        ),
        (
            &[
                "levels",
                "runtime_levels",
                "world_*",
                "weather",
                "end",
                "nether_portal",
                "sculk*",
                "explosion*",
                "native_explosion*",
                "native_level_*",
                "native_world*",
                "native_chunk_*",
                "native_structure*",
                "native_dimensions",
                "native_viewed_levels",
                "viewed_worlds",
                "persist",
                "saving",
                "saves_control",
                "autosave",
                "structures",
                "structure_*",
                "block_*",
                "native_block_*",
                "lightning",
                "piston*",
                "moving_pistons",
                "native_biome_source",
                "native_worldgen_parts",
                "far_terrain_edits",
                "infiniburn",
                "spill",
                "growth",
                "falling_*",
                "native_falling",
                "powder_snow",
                "respawn_anchor",
                "beacon",
                "basins",
                "beds",
                "beehives",
                "campfire",
                "cauldron*",
                "native_cauldron_contents",
                "chiseled_bookshelf",
                "bookshelves",
                "composter",
                "decorated_pot",
                "dispenser",
                "dispense_*",
                "bucket*",
                "brush",
                "banners",
                "brewing_remainder",
                "machines",
                "kinetic*",
                "kinetics",
                "belts",
                "bearings",
                "chutes",
                "funnels",
                "fans",
                "saws",
                "loom",
                "cushions",
                "storage",
                "transactions",
                "processing",
                "stations",
                "carrier_transfers",
                "waxing",
                "vault",
                "container_loot",
                "arms",
                "transient_blocks",
                "debug_stick",
                "native_ground",
                "native_passages",
                "potent_sulfur",
                "splash_water",
                "world_fluids",
                "clip_ray",
                "interaction_shapes",
                "interactions",
                "native_collision_exclusions",
                "native_motion",
                "motion_ids",
                "native_player_*",
                "game",
                "maps",
                "level_can_have_weather",
                "autosave_interval",
                "jigsaw*",
                "cartography",
                "campfire_douse",
                "shelf",
                "station_control",
            ],
            "world",
        ),
    ];
    let module = module_of(target);
    RULES
        .iter()
        .find(|(rules, _)| rules.iter().any(|rule| matches(rule, module)))
        .map_or("other", |(_, domain)| domain)
}

/// Whether `module` matches a rule: `*` stands for any text, anywhere in the rule.
fn matches(rule: &str, module: &str) -> bool {
    let mut pieces = rule.split('*');
    let first = pieces.next().unwrap_or_default();
    let Some(mut rest) = module.strip_prefix(first) else {
        return false;
    };
    let pieces: Vec<&str> = pieces.collect();
    let Some((last, middle)) = pieces.split_last() else {
        return rest.is_empty();
    };
    for piece in middle {
        match rest.find(piece) {
            Some(at) => rest = &rest[at + piece.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// The coverage report for a catalog, as Markdown. Counts are computed, never written by hand.
#[must_use]
pub fn report_doc(catalog: &Catalog, build: &str) -> String {
    let total = catalog.all().len();
    let listenable = catalog.listenable().count();
    let mut out = format!(
        "# Injection points: {build}\n\n\
         Generated by `sapi-surface inject-report` from the game's own `points.json`; do not edit by hand.\n\n\
         {listenable} of the {total} engine functions the staging pass found take an API listener.\n\n\
         | Domain | Points |\n| --- | ---: |\n"
    );
    for (domain, count) in catalog.domain_counts() {
        out.push_str(&format!("| {domain} | {count} |\n"));
    }
    let mut refusals = [0usize; 4];
    for point in catalog.all() {
        if let Some(why) = &point.api_refusal {
            let reason = if why.contains("no API type yet") {
                0
            } else if why.contains("no API handle yet") {
                1
            } else if why.contains("no point site") {
                2
            } else {
                3
            };
            refusals[reason] += 1;
        }
    }
    out.push_str(&format!(
        "\nThe other {} are refused: {} have a parameter with no API type yet, {} a receiver or return with no API handle \
         yet, {} no place to listen (`impl Trait` or a function type), {} for another reason. Those two need the game \
         to add the API types and handles.\n",
        total - listenable,
        refusals[0],
        refusals[1],
        refusals[2],
        refusals[3]
    ));
    let mut returns = [0usize; 3];
    let mut replaceable_count = 0usize;
    let mut at_return = 0usize;
    for point in catalog.listenable() {
        returns[point.returns as usize] += 1;
        replaceable_count += usize::from(replaceable(point));
        at_return += usize::from(point.at_return);
    }
    out.push_str(&format!(
        "\nBy what a listener may do: {} can cancel, {} can set the result, {} neither. {} can be replaced and {} have a \
         place after the body.\n\n\
         The domain is a naming heuristic on the module a function is in; it never decides behaviour.\n",
        returns[Returns::Cancel as usize],
        returns[Returns::Result as usize],
        returns[Returns::None as usize],
        replaceable_count,
        at_return
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXCERPT: &str = include_str!("../tests/fixtures/points-excerpt.json");

    fn catalog() -> Catalog {
        Catalog::parse(EXCERPT).expect("the fixture is real points.json data")
    }

    fn rows(requests: &[&str]) -> Result<Vec<Row>, InjectError> {
        let requests: Vec<Request> = requests
            .iter()
            .map(|r| Request::parse(r).unwrap())
            .collect();
        select(&catalog(), &requests)
    }

    #[test]
    fn a_request_names_a_point_and_where_to_listen() {
        assert_eq!(
            Request::parse("settle_rain_fog").unwrap(),
            Request {
                name: "settle_rain_fog".into(),
                kind: Kind::Head
            }
        );
        assert_eq!(
            Request::parse("settle_rain_fog:return").unwrap().kind,
            Kind::Return
        );
        assert!(Request::parse("settle_rain_fog:tail").is_err());
        assert!(Request::parse("").is_err());
        assert!(Request::parse("bad name").is_err());
    }

    #[test]
    fn a_head_row_names_the_games_own_function() {
        let rows = rows(&["tick_block_entities"]).unwrap();
        assert_eq!(
            rows[0].at,
            "horizon_client::game::block_entity_ticks::Game<'_>::tick_block_entities"
        );
        assert_eq!(rows[0].id, "sapi_tick_block_entities_head");
        assert_eq!(rows[0].record, "TickBlockEntitiesArgs");
        assert_eq!(
            rows[0].toml(),
            "[[inject]]\nid = \"sapi_tick_block_entities_head\"\nat = \"horizon_client::game::block_entity_ticks::Game<'_>::tick_block_entities\"\nkind = \"head\"\nwith = \"sapi_tick_block_entities_head\"\n"
        );
    }

    #[test]
    fn unknown_and_refused_points_are_refused_by_name() {
        assert_eq!(
            rows(&["no_such_point"]),
            Err(InjectError::UnknownPoint("no_such_point".into()))
        );
        let refused = rows(&["accept_chat"]).unwrap_err();
        assert!(
            matches!(refused, InjectError::Refused { ref name, .. } if name == "accept_chat"),
            "{refused}"
        );
    }

    #[test]
    fn a_return_listener_needs_a_place_after_the_body() {
        assert!(rows(&["settle_rain_fog:return"]).is_ok());
        assert_eq!(
            rows(&["acting_player_name:return"]),
            Err(InjectError::NoReturnPlace("acting_player_name".into()))
        );
    }

    #[test]
    fn a_replace_must_produce_a_value_the_api_carries() {
        assert!(rows(&["settle_rain_fog:replace"]).is_ok(), "returns ()");
        assert!(
            rows(&["arena_loaded:replace"]).is_ok(),
            "returns bool, which the API carries"
        );
        assert_eq!(
            rows(&["tick_block_entities:replace"]),
            Err(InjectError::NotReplaceable {
                name: "tick_block_entities".into(),
                return_ty: "Result<()>".into()
            })
        );
        assert!(matches!(
            rows(&["account_worn:replace"]),
            Err(InjectError::NotReplaceable { .. })
        ));
    }

    #[test]
    fn asking_for_the_same_listener_twice_is_refused() {
        assert_eq!(
            rows(&["settle_rain_fog", "settle_rain_fog"]),
            Err(InjectError::Duplicate("sapi_settle_rain_fog_head".into()))
        );
        assert_eq!(
            rows(&["settle_rain_fog", "settle_rain_fog:return"])
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn domains_follow_the_module_a_function_is_in() {
        let domain = |name: &str| point_domain(&catalog().get(name).unwrap().target);
        assert_eq!(domain("settle_rain_fog"), "render");
        assert_eq!(domain("arena_loaded"), "mobs");
        assert_eq!(domain("button_image_wait"), "input");
        assert_eq!(domain("game_perf_lab_clock"), "performance");
        assert_eq!(domain("activate_exit_portal"), "world");
        assert_eq!(domain("acting_player_name"), "commands");
    }

    #[test]
    fn a_function_outside_the_game_module_is_grouped_by_its_crate() {
        assert_eq!(
            point_domain("horizon_client_render::camera::view_matrix"),
            "render"
        );
        assert_eq!(
            point_domain("horizon_client_input::keybinds::pressed"),
            "input"
        );
        assert_eq!(
            point_domain("horizon_client::game::Game<'_>::tick"),
            "world"
        );
        assert_eq!(
            point_domain("horizon_client::game::zzz_unknown::f"),
            "other"
        );
    }

    #[test]
    fn globs_match_at_the_start_the_end_and_inside() {
        assert!(matches("pad*", "pad_menu"));
        assert!(matches("*_screen", "creative_screen"));
        assert!(matches("native_*draw*", "native_block_entity_draw"));
        assert!(matches("hand", "hand"));
        assert!(!matches("hand", "hands"));
        assert!(!matches("pad*", "upad"));
    }

    #[test]
    fn the_report_counts_what_the_catalog_holds() {
        let doc = report_doc(&catalog(), "Test build");
        assert!(doc.starts_with("# Injection points: Test build"));
        assert!(doc.contains("10 of the 11 engine functions"), "{doc}");
    }

    #[test]
    fn a_file_that_is_not_a_catalog_is_refused() {
        assert!(matches!(
            Catalog::parse("{\"nope\": 1}"),
            Err(InjectError::Catalog(_))
        ));
    }

    #[test]
    fn glue_names_the_marker_listener_and_host_of_each_point() {
        let requests: Vec<Request> = [
            "tick_block_entities",
            "arena_loaded:return",
            "game_perf_lab_clock",
        ]
        .iter()
        .map(|r| Request::parse(r).unwrap())
        .collect();
        let text = glue(&catalog(), &requests).unwrap();
        assert!(text.contains("marker: TickBlockEntitiesHead,\n    args: ::mod_points::TickBlockEntitiesArgs,\n    listener: sapi_tick_block_entities_head,\n    name: \"tick_block_entities\",\n    host: both,"), "{text}");
        assert!(
            text.contains("marker: ArenaLoadedReturn,")
                && text.contains("listener: sapi_arena_loaded_return,")
                && text.contains("host: host,"),
            "{text}"
        );
        assert!(
            text.contains("marker: GamePerfLabClockHead,") && text.contains("host: none,"),
            "{text}"
        );
    }

    #[test]
    fn glue_refuses_what_select_refuses_and_replace() {
        let c = catalog();
        let one = |r: &str| vec![Request::parse(r).unwrap()];
        assert!(matches!(
            glue(&c, &one("accept_chat")),
            Err(InjectError::Refused { .. })
        ));
        assert!(matches!(
            glue(&c, &one("nope")),
            Err(InjectError::UnknownPoint(_))
        ));
        assert_eq!(
            glue(&c, &one("arena_loaded:replace")),
            Err(InjectError::NoGlue("arena_loaded".into()))
        );
        assert!(matches!(
            glue(
                &c,
                &[
                    Request::parse("settle_rain_fog").unwrap(),
                    Request::parse("settle_rain_fog").unwrap()
                ]
            ),
            Err(InjectError::Duplicate(_))
        ));
    }
}
