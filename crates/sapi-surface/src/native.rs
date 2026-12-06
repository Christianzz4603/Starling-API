//! Hooks a single game names that SAPI passes through with that game's own argument types.
//!
//! The portable hooks (`portable.rs`) are the ones both games export identically with plain
//! values, so SAPI carries them as its own types. Most of the rest pass game types a neutral crate
//! cannot name: block states, item stacks, screen views. Wrapping those would mean inventing
//! values SAPI cannot read, so these hooks are offered *natively*: the listener sees the game's own
//! types, exactly as the game's export lists them, and the hook is tied to that game.
//!
//! Only `listen` and `cancel` hooks are covered. A `collect` or `replace` hook answers through a
//! return value, which needs its own design, and is counted in [`NativeReport`] instead.
//! Nothing here is invented: names, hosts and argument types are read from the game's export.

use crate::portable::{parse_signature, Shape};
use crate::Surface;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// One hook offered natively.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeHook {
    /// The hook's name, which is also its `Hooks` trait method.
    pub name: String,
    /// `server`, `client` or `both`.
    pub side: String,
    /// Whether the listener may cancel (the game reads the event's `cancelled` flag).
    pub cancel: bool,
    /// The host parameter as the trait method writes it, such as `&mut dyn ServerHost`.
    pub host: String,
    /// The event type's name in the game's mod API.
    pub event: String,
    /// Whether the event takes a lifetime.
    pub event_lifetime: bool,
    /// The arguments other than `cancelled`, as `(name, type)` with the export's own type text.
    pub args: Vec<(String, String)>,
}

/// Why hooks were not offered natively, as counts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeReport {
    /// Hooks in the export.
    pub hooks: usize,
    /// Offered natively.
    pub native: usize,
    /// Offered by SAPI's portable or lifecycle hooks instead.
    pub portable: usize,
    /// Collect or replace hooks, which answer through a return value.
    pub collect_or_replace: usize,
    /// The trait method has a host or shape this module does not handle yet.
    pub other_shape: usize,
    /// A cancel hook without a `cancelled` flag, or a flag on a listen hook.
    pub bad_cancel: usize,
}

/// What [`native_hooks`] found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeSpec {
    /// The game and build the list was computed from.
    pub game: String,
    /// What was found.
    pub report: NativeReport,
    /// The hooks, in name order.
    pub hooks: Vec<NativeHook>,
}

impl NativeSpec {
    /// The spec's text: a header, then one hook per line so a change shows in a diff.
    ///
    /// # Panics
    /// Never in practice; the types serialize to JSON.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = format!(
            "{{\"game\":{},\"report\":{},\"hooks\":[\n",
            serde_json::to_string(&self.game).expect("string"),
            serde_json::to_string(&self.report).expect("report")
        );
        let lines: Vec<String> = self
            .hooks
            .iter()
            .map(|h| serde_json::to_string(h).expect("hook"))
            .collect();
        text.push_str(&lines.join(",\n"));
        text.push_str("\n]}\n");
        text
    }

    /// Reads a spec written by [`NativeSpec::to_text`].
    ///
    /// # Errors
    /// The parse error, when the text is not a spec.
    pub fn from_text(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }
}

/// Whether a host parameter is a trait object behind a reference, which a listener can borrow.
fn host_is_object(host: &str) -> bool {
    let rest = host
        .strip_prefix("&mut dyn ")
        .or_else(|| host.strip_prefix("&dyn "));
    rest.is_some_and(|name| {
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

/// The hooks of `game`'s export that SAPI passes through natively, minus `skip` (the hooks SAPI
/// already offers under its own names, lifecycle and portable).
#[must_use]
pub fn native_hooks(game_name: &str, surface: &Surface, skip: &[&str]) -> NativeSpec {
    let mut spec = NativeSpec {
        game: game_name.to_owned(),
        ..NativeSpec::default()
    };
    for item in surface.items().filter(|i| i.kind == "hook") {
        let name = item.id.strip_prefix("hook:").unwrap_or(&item.id);
        spec.report.hooks += 1;
        if skip.contains(&name) {
            spec.report.portable += 1;
            continue;
        }
        let cancel = match item.contract.as_deref() {
            Some("listen") => false,
            Some("cancel") => true,
            _ => {
                spec.report.collect_or_replace += 1;
                continue;
            }
        };
        let method = format!("method:Hooks::{name}");
        let shape: Option<Shape> = surface
            .get(&method)
            .and_then(|m| m.signature.as_deref())
            .and_then(parse_signature);
        let Some(shape) = shape else {
            spec.report.other_shape += 1;
            continue;
        };
        let shape_ok = host_is_object(&shape.host)
            && if cancel {
                shape.returns_flow
            } else {
                shape.returns_nothing
            };
        if !shape_ok {
            spec.report.other_shape += 1;
            continue;
        }
        let has_flag = item
            .arguments
            .iter()
            .any(|(n, t)| n == "cancelled" && t == "bool");
        if has_flag != cancel {
            spec.report.bad_cancel += 1;
            continue;
        }
        spec.hooks.push(NativeHook {
            name: name.to_owned(),
            side: item.side.clone().unwrap_or_default(),
            cancel,
            host: shape.host,
            event: shape.event,
            event_lifetime: shape.event_lifetime,
            args: item
                .arguments
                .iter()
                .filter(|(n, _)| n != "cancelled")
                .cloned()
                .collect(),
        });
    }
    spec.hooks.sort_by(|a, b| a.name.cmp(&b.name));
    spec.report.native = spec.hooks.len();
    spec
}

/// Names that stay as they are in a type: the language's and the standard library's.
const STD: [&str; 25] = [
    "mut", "dyn", "const", "Option", "Vec", "String", "str", "Box", "bool", "char", "u8", "u16",
    "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32", "f64",
    "Result",
];

/// Standard-library names the export writes bare, with the path that resolves in a mod crate.
const STD_PATHS: [(&str, &str); 8] = [
    ("Arc", "::std::sync::Arc"),
    ("Path", "::std::path::Path"),
    ("PathBuf", "::std::path::PathBuf"),
    ("Duration", "::std::time::Duration"),
    ("BTreeMap", "::std::collections::BTreeMap"),
    ("BTreeSet", "::std::collections::BTreeSet"),
    ("HashMap", "::std::collections::HashMap"),
    ("HashSet", "::std::collections::HashSet"),
];

/// Game types an argument carries by value that are not `Copy` in Starling v0.9.0, so a listener
/// borrows them instead. The adapter's `all_hooks` test compiles every native hook against the real
/// SDK, so a type that stops being `Copy` or starts being one is caught there, not guessed.
const NOT_COPY: [&str; 4] = ["Compound", "Placement", "RecipeBookIdentity", "SpawnerKey"];

/// Whether an argument arrives as an owned value a listener can only borrow.
fn is_borrowed_value(ty: &str) -> bool {
    let mut base = ty;
    while let Some(inner) = base
        .strip_prefix("Option<")
        .and_then(|t| t.strip_suffix('>'))
    {
        base = inner;
    }
    NOT_COPY.contains(&base)
}

/// Writes a type from the export as a path that resolves anywhere in a mod crate: the game's own
/// names become `::mod_api::<name>`, and the language's and standard library's stay.
#[must_use]
pub fn qualify(ty: &str) -> String {
    let bytes = ty.as_bytes();
    let mut out = String::with_capacity(ty.len() + 16);
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c == '\'' {
            // A lifetime: copy its name untouched.
            out.push(c);
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                out.push(bytes[i] as char);
                i += 1;
            }
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &ty[start..i];
            let after_path = ty[..start].ends_with("::");
            if after_path || STD.contains(&word) {
                out.push_str(word);
            } else if let Some((_, path)) = STD_PATHS.iter().find(|(name, _)| *name == word) {
                out.push_str(path);
            } else {
                out.push_str("::mod_api::");
                out.push_str(word);
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// `add_attribute_tooltips` becomes `AddAttributeTooltips`.
fn pascal(name: &str) -> String {
    name.split('_')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut chars = p.chars();
            chars
                .next()
                .map(|f| f.to_ascii_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        })
        .collect()
}

/// Whether an argument type is a mutable reference, which the view reborrows.
fn is_mut_ref(ty: &str) -> bool {
    ty.starts_with("&'a mut")
}

/// The host as a field type with the view's lifetime.
fn host_field(host: &str) -> String {
    let rest = host.trim_start_matches('&');
    let (mutable, object) = match rest.strip_prefix("mut ") {
        Some(object) => ("mut ", object),
        None => ("", rest),
    };
    format!("&'a {mutable}{}", qualify(object))
}

/// The items one native hook adds to a mod: its marker, its view, and their event and point impls.
/// `$crate` stands for the adapter crate, so the text is for a `macro_rules!` body.
#[must_use]
pub fn items(hook: &NativeHook) -> String {
    let p = pascal(&hook.name);
    let mut s = String::new();
    let _ = writeln!(s, "pub struct {p};");
    let _ = writeln!(
        s,
        "pub struct {p}View<'a> {{\n    pub host: {},",
        host_field(&hook.host)
    );
    for (name, ty) in &hook.args {
        let borrow = if is_borrowed_value(ty) { "&'a " } else { "" };
        let _ = writeln!(s, "    pub {name}: {borrow}{},", qualify(ty));
    }
    if hook.cancel {
        s.push_str("    pub cancelled: bool,\n");
    }
    s.push_str("}\n");
    let _ = writeln!(
        s,
        "impl $crate::events::Event for {p} {{ type View<'a> = {p}View<'a>; }}"
    );
    let _ = writeln!(
        s,
        "impl $crate::inject::Point for {p} {{\n    const NAME: &'static str = \"{}\";\n    fn slot() -> &'static ::std::sync::OnceLock<$crate::events::EventBus<Self>> {{\n        static SLOT: ::std::sync::OnceLock<$crate::events::EventBus<{p}>> = ::std::sync::OnceLock::new();\n        &SLOT\n    }}\n}}",
        hook.name
    );
    s
}

/// The `Hooks` method that forwards the game's event to the hook's listeners.
#[must_use]
pub fn method(hook: &NativeHook) -> String {
    let p = pascal(&hook.name);
    let life = if hook.event_lifetime { "<'_>" } else { "" };
    let host_ty = qualify(&hook.host);
    let mut fields = String::new();
    for (name, ty) in &hook.args {
        if is_mut_ref(ty) {
            let _ = write!(fields, "{name}: &mut *event.{name}, ");
        } else if is_borrowed_value(ty) {
            let _ = write!(fields, "{name}: &event.{name}, ");
        } else {
            let _ = write!(fields, "{name}: event.{name}, ");
        }
    }
    let (attribute, ret, before, cancel_in, after, tail) = if hook.cancel {
        (
            "#[listener(receive_cancelled)] ",
            " -> ::mod_api::Flow",
            "let mut cancelled = event.cancelled; ",
            "cancelled, ",
            "cancelled = view.cancelled; ",
            "event.cancelled = cancelled; ::mod_api::Flow::Continue",
        )
    } else {
        ("", "", "", "", "", "")
    };
    format!(
        "{attribute}fn {name}(&self, host: {host_ty}, event: &mut ::mod_api::{event}{life}){ret} {{ {before}if let Some(bus) = <sapi_hooks::{p} as $crate::inject::Point>::slot().get() {{ let mut view = sapi_hooks::{p}View {{ host, {fields}{cancel_in}}}; bus.dispatch(&mut view); {after}}} {tail} }}",
        name = hook.name,
        event = hook.event,
    )
}

/// The counts and hook list of a spec, as Markdown. Counts are computed, never written by hand.
#[must_use]
pub fn coverage_doc(spec: &NativeSpec) -> String {
    let r = &spec.report;
    let mut s = format!(
        "# Native hooks: {}\n\n<!-- Generated by `sapi-surface gen-native`. Do not edit by hand. -->\n\n\
         Hooks that pass the game's own types, offered with those types (`spec/starling-native-hooks.json`).\n\n\
         **Using one.** List it in `mod_entry!` (`hooks: [thunder_change]`), then register a closure for its marker in the\n\
         `sapi_hooks` module the macro writes: `sapi_starling::native::install(|b| b.on::<sapi_hooks::ThunderChange>(Options::default(), |e| ...))`.\n\
         The listener gets a view with `host`, one field per argument below with the game's own type, and `cancelled` on a\n\
         cancel hook. `Copy` values arrive by value, so changing them does not reach the game; `&mut` arguments are the game's\n\
         own places and changing them does; owned values that are not `Copy` arrive as references. A hook that is not listed\n\
         has no marker, so listening to it is a compile error.\n\n\
         **What was checked.** A mod that lists all of these hooks compiles against the real Starling v0.9.0 SDK as a\n\
         `Hooks` impl, and a test installs listeners that use each kind of argument. No hook has been fired by a running\n\
         game, and the method that forwards each one has not been run.\n\n\
         | Count | What |\n| ---: | --- |\n| {} | hooks in the game's export |\n| {} | **offered natively** (listen or cancel) |\n\
         | {} | offered as lifecycle or portable hooks instead |\n| {} | collect or replace hooks (answer through a return value) |\n\
         | {} | have a host or method shape not handled yet |\n| {} | have an inconsistent cancel flag |\n\n\
         | Hook | Side | Kind | Arguments |\n| --- | --- | --- | --- |\n",
        spec.game, r.hooks, r.native, r.portable, r.collect_or_replace, r.other_shape, r.bad_cancel
    );
    for hook in &spec.hooks {
        let args: Vec<String> = hook
            .args
            .iter()
            .map(|(n, t)| format!("`{n}: {t}`"))
            .collect();
        let _ = writeln!(
            s,
            "| `{}` | {} | {} | {} |",
            hook.name,
            hook.side,
            if hook.cancel { "cancel" } else { "listen" },
            args.join(", ")
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(cancel: bool) -> NativeHook {
        NativeHook {
            name: "add_attribute_tooltips".into(),
            side: "client".into(),
            cancel,
            host: "&dyn ClientHost".into(),
            event: "AddAttributeTooltipsEvent".into(),
            event_lifetime: true,
            args: vec![
                ("player".into(), "Option<u128>".into()),
                ("stack".into(), "&'a item::item_stack::ItemStack".into()),
                ("lines".into(), "&'a mut Vec<(text::Text, u32)>".into()),
            ],
        }
    }

    #[test]
    fn game_names_are_qualified_and_the_languages_stay() {
        assert_eq!(qualify("BlockState"), "::mod_api::BlockState");
        assert_eq!(qualify("Option<u128>"), "Option<u128>");
        assert_eq!(
            qualify("&'a item::item_stack::ItemStack"),
            "&'a ::mod_api::item::item_stack::ItemStack"
        );
        assert_eq!(
            qualify("&'a mut Vec<(text::Text, u32)>"),
            "&'a mut Vec<(::mod_api::text::Text, u32)>"
        );
        assert_eq!(
            qualify("&'a mut dyn DrawContext"),
            "&'a mut dyn ::mod_api::DrawContext"
        );
        assert_eq!(qualify("&'a mut[f64; 3]"), "&'a mut[f64; 3]");
        assert_eq!(qualify("ScreenView<'a>"), "::mod_api::ScreenView<'a>");
    }

    #[test]
    fn the_view_holds_the_host_and_every_argument_with_the_games_types() {
        let text = items(&hook(false));
        assert!(
            text.contains("pub host: &'a dyn ::mod_api::ClientHost"),
            "{text}"
        );
        assert!(
            text.contains("pub stack: &'a ::mod_api::item::item_stack::ItemStack,"),
            "{text}"
        );
        assert!(!text.contains("cancelled"), "a listen hook has no flag");
        assert!(items(&hook(true)).contains("pub cancelled: bool,"));
    }

    #[test]
    fn the_method_reborrows_mutable_arguments_and_returns_the_flow_of_a_cancel_hook() {
        let listen = method(&hook(false));
        assert!(listen.contains("lines: &mut *event.lines, "), "{listen}");
        assert!(listen.contains("stack: event.stack, "), "{listen}");
        assert!(!listen.contains("Flow") && !listen.contains("receive_cancelled"));
        let cancel = method(&hook(true));
        assert!(
            cancel.starts_with("#[listener(receive_cancelled)] fn add_attribute_tooltips("),
            "{cancel}"
        );
        assert!(
            cancel.contains("-> ::mod_api::Flow")
                && cancel.contains("event.cancelled = cancelled;"),
            "{cancel}"
        );
    }

    #[test]
    fn owned_values_that_are_not_copy_are_borrowed_and_std_names_get_paths() {
        let mut h = hook(false);
        h.args = vec![
            ("key".into(), "SpawnerKey".into()),
            ("nbt".into(), "Option<Compound>".into()),
            ("wait".into(), "Duration".into()),
        ];
        let (view, call) = (items(&h), method(&h));
        assert!(
            view.contains("pub key: &'a ::mod_api::SpawnerKey,"),
            "{view}"
        );
        assert!(
            view.contains("pub nbt: &'a Option<::mod_api::Compound>,"),
            "{view}"
        );
        assert!(view.contains("pub wait: ::std::time::Duration,"), "{view}");
        assert!(
            call.contains("key: &event.key, ") && call.contains("wait: event.wait, "),
            "{call}"
        );
    }

    #[test]
    fn a_mutable_host_stays_mutable() {
        let mut h = hook(false);
        h.host = "&mut dyn ServerHost".into();
        assert!(items(&h).contains("pub host: &'a mut dyn ::mod_api::ServerHost,"));
        assert!(host_is_object("&mut dyn ServerHost") && host_is_object("&dyn LevelHost"));
        assert!(!host_is_object("HostSide") && !host_is_object("&RegistrationContext"));
    }

    #[test]
    fn a_spec_survives_its_own_text() {
        let spec = NativeSpec {
            game: "Test".into(),
            report: NativeReport {
                hooks: 1,
                native: 1,
                ..NativeReport::default()
            },
            hooks: vec![hook(true)],
        };
        assert_eq!(NativeSpec::from_text(&spec.to_text()).unwrap(), spec);
        assert!(coverage_doc(&spec).contains("| `add_attribute_tooltips` | client | cancel |"));
    }
}
