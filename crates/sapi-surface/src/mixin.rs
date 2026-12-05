//! Mixin targets: the game functions a native mod can change from inside, not just listen at.
//!
//! Starling's staging pass also writes `internals.json`, one entry per item of the game a native
//! mod may name: functions, methods, fields, types. A `[[native.mixin]]` row targets one function
//! by its path and can change its start, its return value, one call inside it, or its whole body.
//!
//! This module lists the functions that can take a mixin by Starling's documented refusal rules
//! (`docs/modding/src/concepts/native-route/2-mixins.md`), groups them by domain, and says which
//! of them also have a listener point. The rules are applied to the signature text, so a function
//! whose *body* breaks a rule (a `static`, a location macro) or that is `#[inline(always)]` cannot
//! be seen here: the game's own build is the final check, and its refusal names the function.

use std::collections::HashSet;

use serde::Deserialize;

use crate::inject::{point_domain, Catalog};

/// One item of `internals.json`, reduced to what mixin targeting needs.
#[derive(Clone, Debug, Deserialize)]
struct Item {
    path: String,
    kind: String,
    #[serde(default)]
    signature: String,
    #[serde(default)]
    cfg: Option<String>,
}

/// Why a function cannot take a mixin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// Generic over a type or const, or inside an `impl` block that is.
    Generic,
    /// Takes `impl Trait`.
    ImplTrait,
    /// Returns `!`.
    Never,
    /// Takes `self` by value.
    SelfByValue,
    /// `const`, `async` or `unsafe`.
    Qualified,
    /// Exists only under a `cfg`.
    Cfg,
    /// In a crate below the game crate, where only functions marked `replaceable` take a mixin.
    LowerCrate,
}

impl Refusal {
    /// A short phrase for reports.
    #[must_use]
    pub fn describe(self) -> &'static str {
        match self {
            Refusal::Generic => "generic over a type or const",
            Refusal::ImplTrait => "takes `impl Trait`",
            Refusal::Never => "returns `!`",
            Refusal::SelfByValue => "takes `self` by value",
            Refusal::Qualified => "`const`, `async` or `unsafe`",
            Refusal::Cfg => "exists only under a `cfg`",
            Refusal::LowerCrate => "in a crate below the game crate",
        }
    }
}

/// A function of the game and whether it can take a mixin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The function's path, as a `[[native.mixin]]` row's `target` names it.
    pub path: String,
    /// The first rule its signature breaks, if any.
    signature_refusal: Option<Refusal>,
    /// In a crate below the game crate and not marked `replaceable`.
    unmarked_lower_crate: bool,
}

impl Target {
    /// The first reason the function cannot take a mixin, if any.
    #[must_use]
    pub fn refusal(&self) -> Option<Refusal> {
        if self.unmarked_lower_crate {
            Some(Refusal::LowerCrate)
        } else {
            self.signature_refusal
        }
    }
}

/// Every function of one game build, with the mixin rules applied.
#[derive(Debug)]
pub struct Targets {
    all: Vec<Target>,
}

/// A catalog that is not an `internals.json`.
#[derive(Debug, PartialEq, Eq)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "not an internals.json: {}", self.0)
    }
}

impl std::error::Error for ParseError {}

impl Targets {
    /// Reads an `internals.json`.
    ///
    /// # Errors
    /// [`ParseError`] when the text is not an internals catalog.
    pub fn parse(json: &str) -> Result<Self, ParseError> {
        #[derive(Deserialize)]
        struct File {
            internals: Vec<Item>,
        }
        let File { internals } = serde_json::from_str(json).map_err(|e| ParseError(e.to_string()))?;
        let all = internals
            .iter()
            .filter(|item| item.kind == "fn" || item.kind == "method")
            .map(|item| Target {
                path: item.path.clone(),
                signature_refusal: refusal(item),
                unmarked_lower_crate: !item.path.starts_with("horizon_client::"),
            })
            .collect();
        Ok(Self { all })
    }

    /// Records the functions of lower crates that the game marks `replaceable`.
    ///
    /// `internals.json` does not show the marker, but the game gives each marked function a point,
    /// so the lower-crate entries of `points.json` are exactly the marked ones (checked on v0.9.0:
    /// 44 points outside the game crate, and the staging pass reports 44 marked slots there).
    pub fn mark_replaceable<'a>(&mut self, paths: impl IntoIterator<Item = &'a str>) {
        let marked: HashSet<&str> = paths.into_iter().collect();
        for target in &mut self.all {
            if marked.contains(target.path.as_str()) {
                target.unmarked_lower_crate = false;
            }
        }
    }

    /// Every function, taking a mixin or not.
    #[must_use]
    pub fn all(&self) -> &[Target] {
        &self.all
    }

    /// The functions that can take a mixin.
    pub fn open(&self) -> impl Iterator<Item = &Target> {
        self.all.iter().filter(|t| t.refusal().is_none())
    }

    /// The function at `path`.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<&Target> {
        self.all.iter().find(|t| t.path == path)
    }
}

/// The first rule an item breaks, in the order the docs list them.
fn refusal(item: &Item) -> Option<Refusal> {
    if item.cfg.is_some() {
        return Some(Refusal::Cfg);
    }
    // A method is written `impl Type { fn name (...) }`; the function is what is inside the braces.
    let (header, function) = match item.signature.strip_prefix("impl") {
        Some(rest) => match rest.split_once(" { ") {
            Some((header, body)) => (Some(header), body.strip_suffix(" }").unwrap_or(body)),
            None => (None, item.signature.as_str()),
        },
        None => (None, item.signature.as_str()),
    };
    if function.starts_with("const fn") || function.starts_with("async fn") || function.starts_with("unsafe fn") {
        return Some(Refusal::Qualified);
    }
    let impl_generic = header.is_some_and(|h| has_type_or_const_params(h.trim_start().strip_prefix('<')));
    let fn_generic = function
        .strip_prefix("fn ")
        .and_then(|rest| rest.split_once(" <"))
        .is_some_and(|(name, after)| !name.contains(' ') && has_type_or_const_params(Some(after)));
    if impl_generic || fn_generic {
        return Some(Refusal::Generic);
    }
    if function.split("->").next().is_some_and(|params| contains_word(params, "impl")) {
        return Some(Refusal::ImplTrait);
    }
    if function.contains("-> !") {
        return Some(Refusal::Never);
    }
    if function.contains("(self") || function.contains("( self") || function.contains("(mut self") || function.contains("( mut self") {
        return Some(Refusal::SelfByValue);
    }
    None
}

/// Whether the generic parameter list that starts `after` (text just past `<`) has a type or
/// const parameter. A parameter that begins with `'` is a lifetime, which the rules allow.
fn has_type_or_const_params(after: Option<&str>) -> bool {
    let Some(after) = after else {
        return false;
    };
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut params: Vec<&str> = Vec::new();
    for (at, ch) in after.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => {
                if depth == 0 {
                    params.push(&after[start..at]);
                    break;
                }
                depth -= 1;
            }
            ',' if depth == 0 => {
                params.push(&after[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    params.iter().map(|p| p.trim()).any(|p| !p.is_empty() && !p.starts_with('\''))
}

/// Whether `word` appears in `text` as a whole word.
fn contains_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_')).any(|w| w == word)
}

/// The mixin coverage report as Markdown. Counts are computed, never written by hand.
#[must_use]
pub fn report_doc(targets: &Targets, points: &Catalog, build: &str) -> String {
    let mut targets = Targets { all: targets.all.clone() };
    targets.mark_replaceable(points.all().iter().map(|p| p.target.as_str()));
    let targets = &targets;
    let listener: HashSet<&str> = points.listenable().map(|p| p.target.as_str()).collect();
    let total = targets.all().len();
    let open = targets.open().count();
    let mut out = format!(
        "# Mixin targets: {build}\n\n\
         Generated by `sapi-surface mixin-report` from the game's own `internals.json` and `points.json`; do not edit by hand.\n\n\
         {open} of the {total} functions and methods in the catalog can take a `[[native.mixin]]` by Starling's documented \
         rules. {} of them also have a listener point, which needs no mixin.\n\n\
         | Domain | Mixin targets | With a listener point |\n| --- | ---: | ---: |\n",
        targets.open().filter(|t| listener.contains(t.path.as_str())).count()
    );
    let mut rows: Vec<(&'static str, usize, usize)> = Vec::new();
    for target in targets.open() {
        let domain = point_domain(&target.path);
        let with_listener = usize::from(listener.contains(target.path.as_str()));
        match rows.iter_mut().find(|r| r.0 == domain) {
            Some(row) => {
                row.1 += 1;
                row.2 += with_listener;
            }
            None => rows.push((domain, 1, with_listener)),
        }
    }
    rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    for (domain, count, with_listener) in rows {
        out.push_str(&format!("| {domain} | {count} | {with_listener} |\n"));
    }
    let mut refused: Vec<(Refusal, usize)> = Vec::new();
    for target in targets.all() {
        if let Some(why) = target.refusal() {
            match refused.iter_mut().find(|r| r.0 == why) {
                Some(row) => row.1 += 1,
                None => refused.push((why, 1)),
            }
        }
    }
    refused.sort_by_key(|row| std::cmp::Reverse(row.1));
    out.push_str("\nRefused:\n\n");
    for (why, count) in refused {
        out.push_str(&format!("- {count}: {}\n", why.describe()));
    }
    // The crates below the game crate: how many functions each has and how many the game opens.
    let mut lower: Vec<(&str, usize, usize)> = Vec::new();
    for target in targets.all().iter().filter(|t| !t.path.starts_with("horizon_client::")) {
        let krate = target.path.split("::").next().unwrap_or_default();
        let open = usize::from(target.refusal() != Some(Refusal::LowerCrate));
        match lower.iter_mut().find(|row| row.0 == krate) {
            Some(row) => {
                row.1 += 1;
                row.2 += open;
            }
            None => lower.push((krate, 1, open)),
        }
    }
    lower.sort_by_key(|row| std::cmp::Reverse(row.1));
    out.push_str("\nCrates below the game crate, where a function takes a mixin only if the game marks it `replaceable`:\n\n| Crate | Functions | Marked |\n| --- | ---: | ---: |\n");
    for (krate, count, marked) in lower {
        out.push_str(&format!("| {krate} | {count} | {marked} |\n"));
    }
    out.push_str(
        "\nA body that declares a `static`, thread-local or `macro_rules!`, uses a location macro, or is `#[inline(always)]` \
         is also refused by the game's build, and cannot be seen here; the build names the function. Only one mod can take \
         an `OVERWRITE` of a function. The domain is a naming heuristic on the module; it never decides behaviour.\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, signature: &str, cfg: Option<&str>) -> Item {
        Item { path: path.into(), kind: "method".into(), signature: signature.into(), cfg: cfg.map(Into::into) }
    }

    fn check(signature: &str) -> Option<Refusal> {
        refusal(&item("horizon_client::game::x::Game<'_>::f", signature, None))
    }

    #[test]
    fn a_plain_method_can_take_a_mixin() {
        assert_eq!(check("impl Game < '_ > { fn tick (& mut self) }"), None);
        assert_eq!(check("fn code_refusal (id : & str) -> Option < String >"), None);
    }

    #[test]
    fn lifetimes_are_not_generics_but_types_and_consts_are() {
        assert_eq!(check("impl < 'a > Game < 'a > { fn item_tables (& self) -> ItemTables < '_ > }"), None);
        assert_eq!(check("impl < T > Bag < T > { fn len (& self) -> usize }"), Some(Refusal::Generic));
        assert_eq!(check("fn pick < T : Into < String > > (t : T)"), Some(Refusal::Generic));
        assert_eq!(check("fn pick < 'a > (t : & 'a str)"), None);
        assert_eq!(check("impl < const N : usize > Row < N > { fn width (& self) -> usize }"), Some(Refusal::Generic));
    }

    #[test]
    fn the_documented_signature_rules_are_applied() {
        assert_eq!(check("impl Dim { const fn new () -> Self }"), Some(Refusal::Qualified));
        assert_eq!(check("fn hook (f : impl FnOnce () + Send)"), Some(Refusal::ImplTrait));
        assert_eq!(check("fn quit () -> !"), Some(Refusal::Never));
        assert_eq!(check("impl Cull { fn checks (self) -> bool }"), Some(Refusal::SelfByValue));
        assert_eq!(check("impl Cull { fn checks (& self) -> bool }"), None);
    }

    #[test]
    fn a_function_under_a_cfg_or_below_the_game_crate_is_refused() {
        let gated = item("horizon_client::game::hud::Game<'_>::offers", "impl Game < '_ > { fn offers (& self) }", Some("target_os = \"android\""));
        assert_eq!(refusal(&gated), Some(Refusal::Cfg));
        let json = r#"{"internals":[
            {"path":"horizon_world::level::tick","kind":"fn","signature":"fn tick ()"},
            {"path":"horizon_world::level::marked","kind":"fn","signature":"fn marked ()"}]}"#;
        let mut targets = Targets::parse(json).unwrap();
        assert_eq!(targets.get("horizon_world::level::tick").unwrap().refusal(), Some(Refusal::LowerCrate));
        targets.mark_replaceable(["horizon_world::level::marked"]);
        assert_eq!(targets.get("horizon_world::level::marked").unwrap().refusal(), None, "a marked function takes a mixin");
        assert_eq!(targets.get("horizon_world::level::tick").unwrap().refusal(), Some(Refusal::LowerCrate));
    }

    #[test]
    fn impl_in_a_return_type_is_not_a_parameter() {
        assert_eq!(check("fn names () -> impl Iterator < Item = u8 >"), None);
    }

    #[test]
    fn only_functions_and_methods_are_targets() {
        let json = r#"{"internals":[
            {"path":"horizon_client::a::f","kind":"fn","signature":"fn f ()"},
            {"path":"horizon_client::a::S","kind":"struct","signature":"struct S ;"},
            {"path":"horizon_client::a::S::x","kind":"field","signature":"x : u8"},
            {"path":"horizon_client::a::g","kind":"fn","signature":"fn g () -> !"}]}"#;
        let targets = Targets::parse(json).unwrap();
        assert_eq!(targets.all().len(), 2);
        assert_eq!(targets.open().count(), 1);
        assert_eq!(targets.get("horizon_client::a::g").unwrap().refusal(), Some(Refusal::Never));
        assert!(targets.get("horizon_client::a::S").is_none());
    }

    #[test]
    fn a_file_that_is_not_internals_is_refused() {
        assert!(Targets::parse("{\"points\": []}").is_err());
    }

    #[test]
    fn the_report_counts_targets_and_listener_overlap() {
        let internals = r#"{"internals":[
            {"path":"horizon_client::game::render_tick::Game<'_>::settle_rain_fog","kind":"method","signature":"impl Game < '_ > { fn settle_rain_fog (& mut self) }"},
            {"path":"horizon_client::game::render_tick::Game<'_>::other","kind":"method","signature":"impl Game < '_ > { fn other (self) }"}]}"#;
        let points = Catalog::parse(include_str!("../tests/fixtures/points-excerpt.json")).unwrap();
        let doc = report_doc(&Targets::parse(internals).unwrap(), &points, "Test build");
        assert!(doc.contains("1 of the 2 functions"), "{doc}");
        assert!(doc.contains("1 of them also have a listener point"), "{doc}");
        assert!(doc.contains("- 1: takes `self` by value"), "{doc}");
    }
}
