//! Hooks a single game names that SAPI passes through with that game's own argument types.
//!
//! The portable hooks (`portable.rs`) are the ones both games export identically with plain
//! values, so SAPI carries them as its own types. Most of the rest pass game types a neutral crate
//! cannot name: block states, item stacks, screen views. Wrapping those would mean inventing
//! values SAPI cannot read, so these hooks are offered *natively*: the listener sees the game's own
//! types, exactly as the game's export lists them, and the hook is tied to that game.
//!
//! `listen`, `cancel`, `collect` and `replace` hooks are covered when the game has a method for
//! them on its `Hooks` trait. A collect hook's output is a field of the event: the view lends it
//! to the listeners and the game reads it back. A replace hook returns `Option<T>`: the view
//! carries `answer: Option<T>` and its value is the method's return. Hooks the game registers
//! through its parts instead have no `Hooks` method and are counted in [`NativeReport`].
//! Nothing here is invented: names, hosts and argument types are read from the game's export.

use crate::portable::{parse_signature, Shape};
use crate::{Item, Surface};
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
    /// For a `collect` hook: the place the listeners fill, as `(name, type)`. The game reads it
    /// back after they ran. A `&'a mut` type is the game's own place; a plain value (`bool`,
    /// `i32`, `f32`) reaches the listener as a mutable borrow and is written back afterwards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out: Option<(String, String)>,
    /// For a `replace` hook: the `T` of the `Option<T>` the game's method returns. The listener
    /// sets it with `answer = Some(..)`; `None` leaves the game's own behaviour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
}

impl NativeHook {
    /// `listen`, `cancel`, `collect` or `replace`: the game's contract for the hook.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        if self.answer.is_some() {
            "replace"
        } else if self.out.is_some() {
            "collect"
        } else if self.cancel {
            "cancel"
        } else {
            "listen"
        }
    }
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
    /// Collect or replace hooks that are not offered here. Each is also counted in exactly one of
    /// `no_method` or `other_shape`; this is not a separate reason.
    pub collect_or_replace: usize,
    /// Hooks with no method on the game's `Hooks` trait. The game registers them through its
    /// parts (a block, an entity, an item), which is a different mechanism not covered here.
    #[serde(default)]
    pub no_method: usize,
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

/// The by-value hosts that carry the active side's host: the game's own enums that borrow a
/// server or client host for the call.
const SIDE_HOSTS: [&str; 2] = ["HostSide", "LevelSide"];

fn is_ident(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Whether a host parameter is one a listener can be given: a trait object behind a reference, a
/// shared reference to one of the game's own types (such as `&RegistrationContext`), or one of the
/// side enums by value.
fn host_is_supported(host: &str) -> bool {
    if SIDE_HOSTS.contains(&host) {
        return true;
    }
    let rest = host
        .strip_prefix("&mut dyn ")
        .or_else(|| host.strip_prefix("&dyn "))
        .or_else(|| host.strip_prefix('&'));
    rest.is_some_and(|name| is_ident(name) && name != "dyn")
}

/// What [`offer`] decided about one hook.
enum Offer {
    /// The hook is offered natively.
    Hook(NativeHook),
    /// A cancel hook without a `cancelled` flag, or a flag on another kind of hook.
    BadCancel,
    /// A host, return or output this module does not forward.
    OtherShape,
}

/// The plain values a collect hook's output may have. They reach the listener as a mutable borrow
/// of a local that is written back to the game's event once the listeners have run.
const VALUE_OUTPUTS: [&str; 3] = ["bool", "f32", "i32"];

/// Decides whether one hook with a `Hooks` method can be forwarded, and how. Everything is read
/// from the export: the method's host and return, the hook's arguments and its `output`.
fn offer(name: &str, item: &Item, contract: &str, shape: Shape) -> Offer {
    if !host_is_supported(&shape.host) {
        return Offer::OtherShape;
    }
    let flagged = item
        .arguments
        .iter()
        .any(|(n, t)| n == "cancelled" && t == "bool");
    let mut hook = NativeHook {
        name: name.to_owned(),
        side: item.side.clone().unwrap_or_default(),
        cancel: false,
        host: shape.host,
        event: shape.event,
        event_lifetime: shape.event_lifetime,
        args: item
            .arguments
            .iter()
            .filter(|(n, _)| n != "cancelled")
            .cloned()
            .collect(),
        out: None,
        answer: None,
    };
    match contract {
        "listen" => {
            if !shape.returns_nothing {
                return Offer::OtherShape;
            }
            if flagged {
                return Offer::BadCancel;
            }
        }
        "cancel" => {
            if !shape.returns_flow {
                return Offer::OtherShape;
            }
            if !flagged {
                return Offer::BadCancel;
            }
            hook.cancel = true;
        }
        "collect" => {
            let Some((out_name, out_type)) = &item.output else {
                return Offer::OtherShape;
            };
            let place = out_type.starts_with("&'a mut ") || VALUE_OUTPUTS.contains(&out_type.as_str());
            if !shape.returns_nothing || !place || hook.args.iter().any(|(n, _)| n == out_name) {
                return Offer::OtherShape;
            }
            if flagged {
                return Offer::BadCancel;
            }
            hook.out = Some((out_name.clone(), out_type.clone()));
        }
        "replace" => {
            let Some(inner) = shape.returns_option else {
                return Offer::OtherShape;
            };
            if hook.args.iter().any(|(n, _)| n == "answer") {
                return Offer::OtherShape;
            }
            if flagged {
                return Offer::BadCancel;
            }
            hook.answer = Some(inner);
        }
        _ => return Offer::OtherShape,
    }
    Offer::Hook(hook)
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
        let contract = item.contract.as_deref().unwrap_or_default();
        let answers_by_value = matches!(contract, "collect" | "replace");
        let method = format!("method:Hooks::{name}");
        let Some(signature) = surface
            .get(&method)
            .and_then(|m| m.signature.as_deref())
        else {
            spec.report.no_method += 1;
            spec.report.collect_or_replace += usize::from(answers_by_value);
            continue;
        };
        let offered = match parse_signature(signature) {
            Some(shape) => offer(name, item, contract, shape),
            None => Offer::OtherShape,
        };
        match offered {
            Offer::Hook(hook) => spec.hooks.push(hook),
            Offer::BadCancel => spec.report.bad_cancel += 1,
            Offer::OtherShape => {
                spec.report.other_shape += 1;
                spec.report.collect_or_replace += usize::from(answers_by_value);
            }
        }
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
    if SIDE_HOSTS.contains(&host) {
        // The side enums borrow the host for the call, so the view carries the borrow's lifetime.
        return format!("{}<'a>", qualify(host));
    }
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
    if let Some((name, ty)) = &hook.out {
        // The game's own place stays as it is; a plain value is lent out as a mutable borrow.
        let place = if is_mut_ref(ty) {
            qualify(ty)
        } else {
            format!("&'a mut {ty}")
        };
        let _ = writeln!(s, "    pub {name}: {place},");
    }
    if let Some(inner) = &hook.answer {
        let _ = writeln!(s, "    pub answer: Option<{}>,", qualify(inner));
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
    let (attribute, mut ret, mut before, mut cancel_in, mut after, mut tail) = if hook.cancel {
        (
            "#[listener(receive_cancelled)] ",
            " -> ::mod_api::Flow".to_owned(),
            "let mut cancelled = event.cancelled; ".to_owned(),
            "cancelled, ".to_owned(),
            "cancelled = view.cancelled; ".to_owned(),
            "event.cancelled = cancelled; ::mod_api::Flow::Continue".to_owned(),
        )
    } else {
        ("", String::new(), String::new(), String::new(), String::new(), String::new())
    };
    if let Some((out, ty)) = &hook.out {
        if is_mut_ref(ty) {
            // The game's own place: reborrow it for the view.
            let _ = write!(cancel_in, "{out}: &mut *event.{out}, ");
        } else {
            // A plain value: lend a local to the listeners and write it back afterwards.
            let _ = write!(before, "let mut {out} = event.{out}; ");
            let _ = write!(cancel_in, "{out}: &mut {out}, ");
            let _ = write!(tail, "event.{out} = {out};");
        }
    }
    if let Some(inner) = &hook.answer {
        // The listeners set `answer`; it is the method's return, so `None` leaves the game's way.
        let _ = write!(ret, " -> Option<{}>", qualify(inner));
        before.push_str("let mut answer = None; ");
        cancel_in.push_str("answer, ");
        after.push_str("answer = view.answer; ");
        tail.push_str("answer");
    }
    // `HostSide` is invariant in its lifetime, so the view gets a reborrow of it, which can be as
    // short as the event's borrows; the other hosts are plain references and are moved in.
    let (host_mut, host_value) = if hook.host == "HostSide" {
        ("mut ", "host.reborrow()")
    } else {
        ("", "host")
    };
    format!(
        "{attribute}fn {name}(&self, {host_mut}host: {host_ty}, event: &mut ::mod_api::{event}{life}){ret} {{ {before}if let Some(bus) = <sapi_hooks::{p} as $crate::inject::Point>::slot().get() {{ let mut view = sapi_hooks::{p}View {{ host: {host_value}, {fields}{cancel_in}}}; bus.dispatch(&mut view); {after}}} {tail} }}",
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
         **Collect and replace.** A `collect` hook's output is the last field of the view, named as the game names it: a `&mut`\n\
         place is the game's own, and a plain value (`bool`, `i32`, `f32`) is a mutable borrow that is written back to the\n\
         game's event after the listeners ran. A `replace` hook's view has `answer: Option<T>`, `None` at first: set it with\n\
         `Some(..)` and it is what the game's method returns; leave it `None` and the game does what it does without a mod.\n\
         Listeners run highest priority first, so a later one sees and may overwrite an earlier one's output or answer.\n\n\
         **Hosts.** `host` is what the game hands the method: a `&dyn`/`&mut dyn` host, `&RegistrationContext` (startup\n\
         hooks), or `HostSide` / `LevelSide` (the side's host, as the game's own enum, reborrowed for the view).\n\n\
         **What was checked.** A mod that lists all of these hooks compiles against the real Starling v0.9.0 SDK as a\n\
         `Hooks` impl, and a test installs listeners that use each kind of argument and output. No hook has been fired by a\n\
         running game, and the method that forwards each one has not been run.\n\n\
         | Count | What |\n| ---: | --- |\n| {} | hooks in the game's export |\n| {} | **offered natively** (listen, cancel, collect or replace) |\n\
         | {} | offered as lifecycle or portable hooks instead |\n\
         | {} | have no method on the game's `Hooks` trait: the game registers them through its parts, not covered yet |\n\
         | {} | have a host or method shape not handled yet |\n| {} | have an inconsistent cancel flag |\n\
         | {} | collect or replace hooks not offered (already counted in the two rows above) |\n\n\
         | Hook | Side | Kind | Arguments |\n| --- | --- | --- | --- |\n",
        spec.game, r.hooks, r.native, r.portable, r.no_method, r.other_shape, r.bad_cancel, r.collect_or_replace
    );
    for hook in &spec.hooks {
        let mut args: Vec<String> = hook
            .args
            .iter()
            .map(|(n, t)| format!("`{n}: {t}`"))
            .collect();
        // The output or answer comes last, marked so it is not mistaken for an input.
        match (&hook.out, &hook.answer) {
            (Some((n, t)), _) => args.push(format!("output `{n}: {t}`")),
            (None, Some(t)) => args.push(format!("answer `Option<{t}>`")),
            (None, None) => {}
        }
        let _ = writeln!(
            s,
            "| `{}` | {} | {} | {} |",
            hook.name,
            hook.side,
            hook.kind(),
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
            out: None,
            answer: None,
        }
    }

    fn collect(out: (&str, &str)) -> NativeHook {
        let mut h = hook(false);
        h.name = "analog_output".into();
        h.event = "AnalogOutputEvent".into();
        h.args = vec![("pos".into(), "BlockPos".into())];
        h.out = Some((out.0.into(), out.1.into()));
        h
    }

    fn replace() -> NativeHook {
        let mut h = hook(false);
        h.name = "adjacent_path_type".into();
        h.event = "AdjacentPathTypeEvent".into();
        h.args = vec![("state".into(), "BlockState".into())];
        h.answer = Some("PathType".into());
        h
    }

    #[test]
    fn a_collect_value_is_lent_out_and_written_back() {
        let h = collect(("output", "i32"));
        let (view, call) = (items(&h), method(&h));
        assert!(view.contains("pub output: &'a mut i32,"), "{view}");
        assert!(call.contains("let mut output = event.output; "), "{call}");
        assert!(call.contains("output: &mut output, "), "{call}");
        assert!(call.contains("event.output = output;"), "{call}");
        assert_eq!(h.kind(), "collect");
    }

    #[test]
    fn a_collect_place_is_the_games_own_and_is_reborrowed() {
        let h = collect(("updates", "&'a mut Vec<NeighbourUpdate>"));
        let (view, call) = (items(&h), method(&h));
        assert!(
            view.contains("pub updates: &'a mut Vec<::mod_api::NeighbourUpdate>,"),
            "{view}"
        );
        assert!(call.contains("updates: &mut *event.updates, "), "{call}");
        assert!(!call.contains("event.updates = "), "{call}");
    }

    #[test]
    fn a_replace_hook_returns_what_the_listeners_answer() {
        let h = replace();
        let (view, call) = (items(&h), method(&h));
        assert!(view.contains("pub answer: Option<::mod_api::PathType>,"), "{view}");
        assert!(call.contains(") -> Option<::mod_api::PathType> {"), "{call}");
        assert!(call.contains("let mut answer = None; "), "{call}");
        assert!(call.contains("answer = view.answer; "), "{call}");
        assert!(call.ends_with("answer }"), "{call}");
        assert_eq!(h.kind(), "replace");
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
        assert!(host_is_supported("&mut dyn ServerHost") && host_is_supported("&dyn LevelHost"));
        assert!(!host_is_supported("&mut Vec<u8>") && !host_is_supported("&dyn"));
    }

    #[test]
    fn a_side_host_is_carried_by_value_and_a_context_by_reference() {
        let mut h = hook(false);
        h.host = "HostSide".into();
        assert!(items(&h).contains("pub host: ::mod_api::HostSide<'a>,"), "{}", items(&h));
        assert!(method(&h).contains("host: ::mod_api::HostSide,"), "{}", method(&h));
        h.host = "&RegistrationContext".into();
        assert!(items(&h).contains("pub host: &'a ::mod_api::RegistrationContext,"));
        assert!(host_is_supported("LevelSide") && host_is_supported("&RegistrationContext"));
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
