//! Parsing a `surface.json` export into a flat list of items.

use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;

/// One named thing a mod can use: a hook, a host method, a type, and so on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The item's id as the export writes it, such as `hook:client_tick_pre`.
    pub id: String,
    /// The hash of the item's contract. Equal ids with equal hashes mean the same contract.
    pub hash: String,
    /// The part of the id before the first `:`, such as `hook` or `method`. A member of an item
    /// (a hook's argument, a type's field or variant) has `_member` added, such as `hook_member`,
    /// so a hook's arguments are not counted as hooks.
    pub kind: String,
    /// For hooks only: `server`, `client` or `both`.
    pub side: Option<String>,
    /// For hooks only: `listen`, `cancel`, `collect` or `replace`.
    pub contract: Option<String>,
    /// For methods, handle items and functions: the Rust signature the export records.
    pub signature: Option<String>,
    /// For hooks only: the hook's arguments, in order, as `(name, Rust type)`. The type is the
    /// text the export records, such as `u128` or `&'a str`.
    pub arguments: Vec<(String, String)>,
    /// For `collect` hooks only: the place the listeners fill, as `(name, Rust type)`. It is not
    /// one of `arguments`; the game's event carries it as a field of the same name.
    pub output: Option<(String, String)>,
}

/// Why an export could not be read.
#[derive(Debug)]
pub enum SurfaceError {
    /// The text is not valid JSON.
    Json(String),
    /// The JSON is valid but is not an export (the top level is not an object).
    NotAnExport,
}

impl fmt::Display for SurfaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(message) => write!(f, "invalid JSON: {message}"),
            Self::NotAnExport => write!(f, "not a surface export: the top level is not an object"),
        }
    }
}

impl std::error::Error for SurfaceError {}

/// The kind of an item from its id: the part before the first `:`, with `_member` added when the
/// name after it has a `.` (the export writes a member as `<owner id>.<member>`).
fn kind_of(id: &str) -> String {
    match id.split_once(':') {
        Some((kind, rest)) if rest.contains('.') => format!("{kind}_member"),
        Some((kind, _)) => kind.to_owned(),
        None => id.to_owned(),
    }
}

/// A hook's `arguments` list as `(name, type)` pairs; entries without both strings are skipped.
fn arguments_of(map: &serde_json::Map<String, Value>) -> Vec<(String, String)> {
    let Some(Value::Array(list)) = map.get("arguments") else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|entry| {
            let name = entry.get("name")?.as_str()?;
            let ty = entry.get("type")?.as_str()?;
            Some((name.to_owned(), ty.to_owned()))
        })
        .collect()
}

/// A hook's `output` as `(name, type)`, when the export records one with both strings.
fn output_of(map: &serde_json::Map<String, Value>) -> Option<(String, String)> {
    let entry = map.get("output")?;
    Some((
        entry.get("name")?.as_str()?.to_owned(),
        entry.get("type")?.as_str()?.to_owned(),
    ))
}

/// The items of one game build's export, by id.
#[derive(Clone, Debug, Default)]
pub struct Surface {
    /// The export's own schema number, when it has one.
    pub schema: Option<u64>,
    items: BTreeMap<String, Item>,
}

impl Surface {
    /// Reads an export. Every object that has a string `id` and a string `hash` becomes an item,
    /// wherever it sits, so nested members (a trait's methods, a hook's fields) count too.
    ///
    /// # Errors
    ///
    /// [`SurfaceError::Json`] for text that is not JSON, [`SurfaceError::NotAnExport`] for JSON
    /// whose top level is not an object.
    pub fn from_json(text: &str) -> Result<Self, SurfaceError> {
        let root: Value = serde_json::from_str(text).map_err(|e| SurfaceError::Json(e.to_string()))?;
        let Value::Object(top) = &root else {
            return Err(SurfaceError::NotAnExport);
        };
        let mut surface = Self {
            schema: top.get("schema").and_then(Value::as_u64),
            items: BTreeMap::new(),
        };
        for (key, value) in top {
            if key != "schema" && key != "hash" {
                surface.walk(value);
            }
        }
        Ok(surface)
    }

    fn walk(&mut self, value: &Value) {
        match value {
            Value::Array(values) => values.iter().for_each(|v| self.walk(v)),
            Value::Object(map) => {
                if let (Some(Value::String(id)), Some(Value::String(hash))) = (map.get("id"), map.get("hash")) {
                    let kind = kind_of(id);
                    let text = |key: &str| map.get(key).and_then(Value::as_str).map(str::to_owned);
                    let (side, contract) = if kind == "hook" { (text("side"), text("contract")) } else { (None, None) };
                    let signature = text("signature");
                    let arguments = if kind == "hook" { arguments_of(map) } else { Vec::new() };
                    let output = if kind == "hook" { output_of(map) } else { None };
                    self.items.insert(id.clone(), Item { id: id.clone(), hash: hash.clone(), kind, side, contract, signature, arguments, output });
                }
                map.values().for_each(|v| self.walk(v));
            }
            _ => {}
        }
    }

    /// Every item, in id order.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }

    /// The item with this id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Item> {
        self.items.get(id)
    }

    /// How many items there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the export holds no items.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Item counts by kind (`hook`, `method`, `type`, ...), in kind order.
    #[must_use]
    pub fn counts_by_kind(&self) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for item in self.items() {
            *counts.entry(item.kind.clone()).or_insert(0) += 1;
        }
        counts
    }

    /// Hook counts by domain (see [`crate::hook_domain`]), then by side.
    #[must_use]
    pub fn hooks_by_domain(&self) -> BTreeMap<&'static str, BTreeMap<String, usize>> {
        let mut out: BTreeMap<&'static str, BTreeMap<String, usize>> = BTreeMap::new();
        for item in self.items().filter(|i| i.kind == "hook") {
            let name = item.id.strip_prefix("hook:").unwrap_or(&item.id);
            let side = item.side.clone().unwrap_or_else(|| "unknown".to_owned());
            *out.entry(crate::hook_domain(name)).or_default().entry(side).or_insert(0) += 1;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_are_not_counted_as_their_owners() {
        let text = r#"{"schema":2,"hooks":[{"id":"hook:a","hash":"1","side":"client","contract":"listen",
            "fields":[{"id":"hook:a.player","hash":"2"}]}],
            "types":[{"id":"type:T","hash":"3","fields":[{"id":"type:T.x","hash":"4"}]}]}"#;
        let surface = Surface::from_json(text).unwrap();
        let counts = surface.counts_by_kind();
        assert_eq!(counts["hook"], 1);
        assert_eq!(counts["hook_member"], 1);
        assert_eq!(counts["type"], 1);
        assert_eq!(counts["type_member"], 1);
    }

    #[test]
    fn hooks_keep_side_and_contract() {
        let text = r#"{"hooks":[{"id":"hook:a","hash":"1","side":"server","contract":"cancel"}]}"#;
        let item = Surface::from_json(text).unwrap().get("hook:a").cloned().unwrap();
        assert_eq!(item.side.as_deref(), Some("server"));
        assert_eq!(item.contract.as_deref(), Some("cancel"));
    }

    #[test]
    fn signatures_are_kept() {
        let text = r#"{"handles":[{"id":"handle:A::new","hash":"1","signature":"fn new() -> Self"}]}"#;
        let item = Surface::from_json(text).unwrap().get("handle:A::new").cloned().unwrap();
        assert_eq!(item.signature.as_deref(), Some("fn new() -> Self"));
    }

    #[test]
    fn hooks_keep_their_arguments_in_order() {
        let text = r#"{"hooks":[{"id":"hook:a","hash":"1","arguments":[{"name":"pos","type":"[i32; 3]"},{"name":"name","type":"&'a str"}]}]}"#;
        let item = Surface::from_json(text).unwrap().get("hook:a").cloned().unwrap();
        assert_eq!(item.arguments, [("pos".to_owned(), "[i32; 3]".to_owned()), ("name".to_owned(), "&'a str".to_owned())]);
    }

    #[test]
    fn a_hooks_output_is_kept_apart_from_its_arguments() {
        let text = r#"{"hooks":[{"id":"hook:a","hash":"1","contract":"collect","arguments":[{"name":"pos","type":"[i32; 3]"}],"output":{"name":"drops","type":"&'a mut Vec<ItemStack>"}},{"id":"hook:b","hash":"2","arguments":[]}]}"#;
        let surface = Surface::from_json(text).unwrap();
        let a = surface.get("hook:a").unwrap();
        assert_eq!(a.output, Some(("drops".to_owned(), "&'a mut Vec<ItemStack>".to_owned())));
        assert_eq!(a.arguments.len(), 1, "the output is not an argument");
        assert_eq!(surface.get("hook:b").unwrap().output, None);
    }

    #[test]
    fn rejects_non_exports() {
        assert!(matches!(Surface::from_json("[]"), Err(SurfaceError::NotAnExport)));
        assert!(matches!(Surface::from_json("{"), Err(SurfaceError::Json(_))));
    }
}
