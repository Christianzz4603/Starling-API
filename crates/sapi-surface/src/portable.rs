//! Finding the hooks SAPI can offer on every backend with one definition.
//!
//! A hook is *portable* when both games export it with the same contract hash, the same argument
//! names and types, and the same trait method signature, so a mod written against it behaves the
//! same on either game, and when its arguments are plain values SAPI can carry without wrapping a
//! game type. This module decides that from two exports. Nothing here is written by hand per hook.
//!
//! Only two kinds of hook are covered so far: `listen` hooks, which only tell the mod something,
//! and `cancel` hooks, whose single answer is the `cancelled` flag. Hooks that collect values from
//! mods or replace the game's answer, and hooks that pass game types, are left for later and are
//! counted in [`Report`] so the gap is visible.

use crate::Surface;
use serde::{Deserialize, Serialize};

/// What a listener may do with a hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// The hook only tells the mod something happened.
    Listen,
    /// The listener may cancel the event; the game reads the `cancelled` flag afterwards.
    Cancel,
}

/// One argument of a portable hook, by how a listener may use it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "as", rename_all = "snake_case")]
pub enum Arg {
    /// Handed to the listener by value. Changing it has no effect on the game.
    Input {
        /// The argument's name.
        name: String,
        /// Its Rust type.
        ty: String,
    },
    /// A string handed to the listener by reference. Changing it is not possible.
    Text {
        /// The argument's name.
        name: String,
    },
    /// A place the listener writes the game's answer into.
    Output {
        /// The argument's name.
        name: String,
        /// The type of the value behind the reference.
        ty: String,
    },
}

impl Arg {
    /// The argument's name.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Arg::Input { name, .. } | Arg::Text { name } | Arg::Output { name, .. } => name,
        }
    }
}

/// A hook both games expose identically, ready to be generated.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortableHook {
    /// The hook's name, such as `animal_tame`.
    pub name: String,
    /// `server`, `client` or `both`.
    pub side: String,
    /// Whether the hook can be cancelled.
    pub kind: Kind,
    /// The arguments other than `cancelled`, in order.
    pub args: Vec<Arg>,
    /// The type of the host parameter exactly as the trait method writes it, such as `&mut dyn ServerHost`.
    pub host: String,
    /// The event type's name in the game's mod API, such as `AnimalTameEvent`.
    pub event: String,
    /// Whether the event type takes a lifetime (`AnimalTameEvent<'_>`).
    pub event_lifetime: bool,
}

/// Why hooks present in both games were not made portable, as counts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// Hooks present in both exports.
    pub in_both: usize,
    /// Portable hooks found.
    pub portable: usize,
    /// The contract hash or the method signature differs between the games.
    pub differs: usize,
    /// The hook collects values from mods or replaces the game's answer.
    pub collect_or_replace: usize,
    /// An argument is a game type or another type SAPI does not carry yet, or a cancel hook has no
    /// `cancelled` flag SAPI can read.
    pub game_types: usize,
    /// The host parameter or the shape of the method is not one SAPI handles yet.
    pub other_shape: usize,
}

/// The result of [`portable_hooks`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Portable {
    /// The portable hooks, in name order.
    pub hooks: Vec<PortableHook>,
    /// Why the others were left out.
    pub report: Report,
}

/// The committed list of portable hooks: what [`portable_hooks`] found, plus where it came from.
/// The build scripts of the crates that use the hooks generate their code from this file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spec {
    /// The first game and the build the list was computed from.
    pub a: String,
    /// The second game and the build.
    pub b: String,
    /// What was found.
    pub report: Report,
    /// The portable hooks.
    pub hooks: Vec<PortableHook>,
}

/// Why a spec file could not be read.
#[derive(Debug)]
pub struct SpecError(pub String);

impl std::fmt::Display for SpecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid portable-hooks spec: {}", self.0)
    }
}

impl std::error::Error for SpecError {}

impl Spec {
    /// Builds a spec from a finished search.
    #[must_use]
    pub fn new(a: &str, b: &str, portable: Portable) -> Self {
        Self {
            a: a.to_owned(),
            b: b.to_owned(),
            report: portable.report,
            hooks: portable.hooks,
        }
    }

    /// The spec's text: a short header, then one hook per line so a change shows in a diff.
    ///
    /// # Panics
    ///
    /// Never in practice; the types serialize to JSON.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = format!(
            "{{\"a\":{},\"b\":{},\"report\":{},\"hooks\":[\n",
            serde_json::to_string(&self.a).expect("string"),
            serde_json::to_string(&self.b).expect("string"),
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

    /// Reads a spec written by [`Spec::to_text`].
    ///
    /// # Errors
    ///
    /// [`SpecError`] when the text is not a spec.
    pub fn from_text(text: &str) -> Result<Self, SpecError> {
        serde_json::from_str(text).map_err(|e| SpecError(e.to_string()))
    }

    /// The hooks and the report, as the generators take them.
    #[must_use]
    pub fn portable(&self) -> Portable {
        Portable {
            hooks: self.hooks.clone(),
            report: self.report.clone(),
        }
    }
}

const PRIMITIVES: [&str; 15] = [
    "bool", "char", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128",
    "usize", "f32",
];

fn is_primitive(ty: &str) -> bool {
    ty == "f64" || PRIMITIVES.contains(&ty)
}

fn is_array(ty: &str) -> bool {
    let Some(body) = ty.strip_prefix('[').and_then(|t| t.strip_suffix(']')) else {
        return false;
    };
    body.split_once("; ").is_some_and(|(element, count)| {
        is_primitive(element) && count.chars().all(|c| c.is_ascii_digit())
    })
}

/// Plain `Copy` values SAPI carries as they are: primitives, arrays of them, and an `Option` of one.
fn is_value(ty: &str) -> bool {
    let plain = |t: &str| is_primitive(t) || is_array(t);
    plain(ty)
        || ty
            .strip_prefix("Option<")
            .and_then(|t| t.strip_suffix('>'))
            .is_some_and(plain)
}

/// The pieces of a `Hooks` trait method signature SAPI needs.
pub(crate) struct Shape {
    pub(crate) host: String,
    pub(crate) event: String,
    pub(crate) event_lifetime: bool,
    pub(crate) returns_flow: bool,
    pub(crate) returns_nothing: bool,
    /// The type inside `Option<..>` when the method returns one, as the export writes it.
    pub(crate) returns_option: Option<String>,
}

pub(crate) fn parse_signature(signature: &str) -> Option<Shape> {
    let open = signature.find("(&self, _: ")?;
    let rest = &signature[open + "(&self, _: ".len()..];
    let (host, rest) = rest.split_once(", _: &mut ")?;
    let (event_part, tail) = rest.split_once(')')?;
    let event: String = event_part
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    let after_event = &event_part[event.len()..];
    let event_lifetime = match after_event {
        "" => false,
        "<'_>" => true,
        _ => return None,
    };
    let tail = tail.trim();
    Some(Shape {
        host: host.to_owned(),
        event,
        event_lifetime,
        returns_flow: tail == "-> runtime::Flow",
        returns_nothing: tail.is_empty(),
        returns_option: tail
            .strip_prefix("-> Option<")
            .and_then(|t| t.strip_suffix('>'))
            .map(str::to_owned),
    })
}

fn host_is_supported(host: &str) -> bool {
    matches!(
        host,
        "&mut dyn ServerHost"
            | "&mut dyn ClientHost"
            | "&dyn ClientHost"
            | "&dyn ServerHost"
            | "&dyn LevelHost"
            | "&mut dyn LevelHost"
    )
}

/// Game types SAPI carries as its own types, because both games define them the same way and the
/// generated code converts them: see `generate::carried`.
pub const CARRIED: [&str; 5] = [
    "BlockPos",
    "EntityRef",
    "PlayerRef",
    "Hand",
    "LevelDimension",
];

fn classify(arguments: &[(String, String)], kind: Kind) -> Option<Vec<Arg>> {
    let mut args = Vec::new();
    let mut cancelled = false;
    for (name, ty) in arguments {
        if name == "cancelled" && ty == "bool" {
            cancelled = true;
        } else if let Some(inner) = ty.strip_prefix("&'a mut") {
            // The export writes `&'a mut[f64; 3]` for arrays, without the space.
            let inner = inner.trim_start();
            if !is_value(inner) {
                return None;
            }
            args.push(Arg::Output {
                name: name.clone(),
                ty: inner.to_owned(),
            });
        } else if CARRIED.contains(&ty.as_str()) {
            args.push(Arg::Input {
                name: name.clone(),
                ty: ty.clone(),
            });
        } else if ty == "&'a str" {
            args.push(Arg::Text { name: name.clone() });
        } else if is_value(ty) {
            args.push(Arg::Input {
                name: name.clone(),
                ty: ty.clone(),
            });
        } else {
            return None;
        }
    }
    (cancelled == (kind == Kind::Cancel)).then_some(args)
}

/// The hooks both exports describe identically that SAPI can carry, minus `skip` (hooks a crate
/// already offers under its own friendlier names).
#[must_use]
pub fn portable_hooks(a: &Surface, b: &Surface, skip: &[&str]) -> Portable {
    let mut out = Portable::default();
    for item in a.items().filter(|i| i.kind == "hook") {
        let name = item.id.strip_prefix("hook:").unwrap_or(&item.id);
        let Some(other) = b.get(&item.id) else {
            continue;
        };
        out.report.in_both += 1;
        let method = format!("method:Hooks::{name}");
        let (sig_a, sig_b) = (
            a.get(&method).and_then(|m| m.signature.as_deref()),
            b.get(&method).and_then(|m| m.signature.as_deref()),
        );
        // The contract hash does not cover the argument list, and the games do rename event
        // fields under an equal hash, so the arguments, side and contract are compared too.
        let same_contract = item.hash == other.hash
            && item.arguments == other.arguments
            && item.side == other.side
            && item.contract == other.contract;
        if !same_contract || sig_a.is_none() || sig_a != sig_b {
            out.report.differs += 1;
            continue;
        }
        if skip.contains(&name) {
            continue;
        }
        let kind = match item.contract.as_deref() {
            Some("listen") => Kind::Listen,
            Some("cancel") => Kind::Cancel,
            _ => {
                out.report.collect_or_replace += 1;
                continue;
            }
        };
        let Some(shape) = sig_a.and_then(parse_signature) else {
            out.report.other_shape += 1;
            continue;
        };
        let shape_ok = host_is_supported(&shape.host)
            && match kind {
                Kind::Listen => shape.returns_nothing,
                Kind::Cancel => shape.returns_flow,
            };
        if !shape_ok {
            out.report.other_shape += 1;
            continue;
        }
        let Some(args) = classify(&item.arguments, kind) else {
            out.report.game_types += 1;
            continue;
        };
        out.hooks.push(PortableHook {
            name: name.to_owned(),
            side: item.side.clone().unwrap_or_default(),
            kind,
            args,
            host: shape.host,
            event: shape.event,
            event_lifetime: shape.event_lifetime,
        });
    }
    out.hooks.sort_by(|x, y| x.name.cmp(&y.name));
    out.report.portable = out.hooks.len();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export(hash: &str, hook_extra: &str, signature: &str) -> Surface {
        Surface::from_json(&format!(
            r#"{{"hooks":[{{"id":"hook:h","hash":"{hash}","side":"server",{hook_extra}}}],
                "traits":[{{"id":"trait:Hooks","hash":"t","methods":[{{"id":"method:Hooks::h","hash":"m","signature":"{signature}"}}]}}]}}"#
        ))
        .unwrap()
    }

    const LISTEN_SIG: &str = "fn h(&self, _: &mut dyn ServerHost, _: &mut HEvent<'_>)";
    const LISTEN: &str = r#""contract":"listen","arguments":[{"name":"pos","type":"[i32; 3]"},{"name":"who","type":"&'a str"},{"name":"out","type":"&'a mut Option<u32>"}]"#;

    #[test]
    fn a_listen_hook_with_plain_arguments_is_portable() {
        let a = export("1", LISTEN, LISTEN_SIG);
        let found = portable_hooks(&a, &a, &[]);
        assert_eq!(found.hooks.len(), 1);
        let hook = &found.hooks[0];
        assert_eq!(
            (
                hook.name.as_str(),
                hook.kind,
                hook.event.as_str(),
                hook.event_lifetime
            ),
            ("h", Kind::Listen, "HEvent", true)
        );
        assert_eq!(hook.host, "&mut dyn ServerHost");
        assert_eq!(
            hook.args[1],
            Arg::Text {
                name: "who".to_owned()
            }
        );
        assert_eq!(
            hook.args[2],
            Arg::Output {
                name: "out".to_owned(),
                ty: "Option<u32>".to_owned()
            }
        );
    }

    #[test]
    fn a_different_hash_or_signature_is_not_portable() {
        let a = export("1", LISTEN, LISTEN_SIG);
        assert_eq!(
            portable_hooks(&a, &export("2", LISTEN, LISTEN_SIG), &[])
                .report
                .differs,
            1
        );
        let other_sig = "fn h(&self, _: &mut dyn ServerHost, _: &mut HEvent)";
        assert_eq!(
            portable_hooks(&a, &export("1", LISTEN, other_sig), &[])
                .report
                .differs,
            1
        );
    }

    #[test]
    fn renamed_arguments_under_an_equal_hash_are_not_portable() {
        let a = export(
            "1",
            r#""contract":"listen","arguments":[{"name":"kind","type":"&'a str"}]"#,
            LISTEN_SIG,
        );
        let b = export(
            "1",
            r#""contract":"listen","arguments":[{"name":"entity_kind","type":"&'a str"}]"#,
            LISTEN_SIG,
        );
        let found = portable_hooks(&a, &b, &[]);
        assert!(found.hooks.is_empty());
        assert_eq!(found.report.differs, 1);
    }

    #[test]
    fn game_types_and_other_contracts_are_counted_not_guessed() {
        let game = r#""contract":"listen","arguments":[{"name":"state","type":"BlockState"}]"#;
        let g = export("1", game, LISTEN_SIG);
        assert_eq!(portable_hooks(&g, &g, &[]).report.game_types, 1);
        let collect = export("1", r#""contract":"collect","arguments":[]"#, LISTEN_SIG);
        assert_eq!(
            portable_hooks(&collect, &collect, &[])
                .report
                .collect_or_replace,
            1
        );
    }

    #[test]
    fn a_cancel_hook_needs_the_flag_and_a_flow_return() {
        let sig = "fn h(&self, _: &mut dyn ServerHost, _: &mut HEvent) -> runtime::Flow";
        let ok = r#""contract":"cancel","arguments":[{"name":"id","type":"u32"},{"name":"cancelled","type":"bool"}]"#;
        let a = export("1", ok, sig);
        let found = portable_hooks(&a, &a, &[]);
        assert_eq!(found.hooks[0].kind, Kind::Cancel);
        assert_eq!(
            found.hooks[0].args,
            [Arg::Input {
                name: "id".to_owned(),
                ty: "u32".to_owned()
            }]
        );
        assert!(!found.hooks[0].event_lifetime);
        // A cancel hook with no `cancelled` argument is not understood, so it is left out.
        let no_flag = export("1", r#""contract":"cancel","arguments":[]"#, sig);
        assert_eq!(portable_hooks(&no_flag, &no_flag, &[]).report.game_types, 1);
    }

    #[test]
    fn a_level_hosted_hook_is_portable() {
        let sig = "fn h(&self, _: &dyn LevelHost, _: &mut HEvent)";
        let level =
            r#""contract":"listen","arguments":[{"name":"dimension","type":"LevelDimension"}]"#;
        let a = export("1", level, sig);
        let found = portable_hooks(&a, &a, &[]);
        assert_eq!(found.hooks.len(), 1);
        assert_eq!(found.hooks[0].host, "&dyn LevelHost");
        let unknown = "fn h(&self, _: &dyn OtherHost, _: &mut HEvent)";
        let b = export("1", level, unknown);
        assert_eq!(portable_hooks(&b, &b, &[]).report.other_shape, 1);
    }

    #[test]
    fn an_answer_array_written_without_a_space_is_understood() {
        let args = [("target".to_owned(), "&'a mut[f64; 3]".to_owned())];
        assert_eq!(
            classify(&args, Kind::Listen),
            Some(vec![Arg::Output {
                name: "target".to_owned(),
                ty: "[f64; 3]".to_owned()
            }])
        );
    }

    #[test]
    fn carried_game_types_are_inputs_only() {
        let args = [
            ("a".to_owned(), "Option<[i32; 3]>".to_owned()),
            ("b".to_owned(), "BlockPos".to_owned()),
            ("d".to_owned(), "PlayerRef".to_owned()),
            ("e".to_owned(), "Hand".to_owned()),
            ("f".to_owned(), "LevelDimension".to_owned()),
            ("c".to_owned(), "Option<BlockPos>".to_owned()),
        ];
        assert_eq!(classify(&args[..5], Kind::Listen).map(|a| a.len()), Some(5));
        assert!(
            classify(&args[5..], Kind::Listen).is_none(),
            "only a plain value of a carried type is carried"
        );
    }

    #[test]
    fn a_spec_survives_a_round_trip_through_text() {
        let a = export("1", LISTEN, LISTEN_SIG);
        let spec = Spec::new("A", "B", portable_hooks(&a, &a, &[]));
        let text = spec.to_text();
        assert_eq!(
            text.lines().count(),
            3,
            "a header line, one line per hook, and a footer"
        );
        assert_eq!(Spec::from_text(&text).unwrap(), spec);
        assert!(Spec::from_text("{}").is_err());
    }

    #[test]
    fn skipped_hooks_are_left_out_without_being_counted_as_gaps() {
        let a = export("1", LISTEN, LISTEN_SIG);
        let found = portable_hooks(&a, &a, &["h"]);
        assert!(found.hooks.is_empty());
        assert_eq!(
            found.report,
            Report {
                in_both: 1,
                ..Report::default()
            }
        );
    }
}
