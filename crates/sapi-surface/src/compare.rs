//! Comparing two builds' exports.

use crate::Surface;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// How the items of one kind compare between two builds, `a` and `b`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KindCounts {
    /// Same id, same contract hash.
    pub identical: usize,
    /// Same id and the same recorded signature, but a different hash: only other metadata differs
    /// (the export records, for example, whether an item is usable from WebAssembly mods, and one
    /// game's exporter may omit a field the other writes). A mod can call it the same way.
    pub same_signature: usize,
    /// Same id, different contract: a mod can rely on different things.
    pub changed: usize,
    /// Only in `a`.
    pub only_a: usize,
    /// Only in `b`.
    pub only_b: usize,
}

/// The result of [`compare`].
#[derive(Clone, Debug, Default)]
pub struct Comparison {
    /// Counts by item kind.
    pub by_kind: BTreeMap<String, KindCounts>,
    /// Ids present in both with equal hashes. A portable facade can use these directly.
    pub identical: Vec<String>,
    /// Ids present in both with different hashes but the same recorded signature.
    pub same_signature: Vec<String>,
    /// Ids present in both whose contract differs (a different signature, or a different hash for
    /// an item kind that records no signature).
    pub changed: Vec<String>,
    /// Ids only in `a`.
    pub only_a: Vec<String>,
    /// Ids only in `b`.
    pub only_b: Vec<String>,
}

/// Compares two exports item by item.
#[must_use]
pub fn compare(a: &Surface, b: &Surface) -> Comparison {
    let mut out = Comparison::default();
    for item in a.items() {
        let counts = out.by_kind.entry(item.kind.clone()).or_default();
        match b.get(&item.id) {
            Some(other) if other.hash == item.hash => {
                counts.identical += 1;
                out.identical.push(item.id.clone());
            }
            Some(other) if item.signature.is_some() && item.signature == other.signature => {
                counts.same_signature += 1;
                out.same_signature.push(item.id.clone());
            }
            Some(_) => {
                counts.changed += 1;
                out.changed.push(item.id.clone());
            }
            None => {
                counts.only_a += 1;
                out.only_a.push(item.id.clone());
            }
        }
    }
    for item in b.items().filter(|i| a.get(&i.id).is_none()) {
        out.by_kind.entry(item.kind.clone()).or_default().only_b += 1;
        out.only_b.push(item.id.clone());
    }
    out
}

impl Comparison {
    /// A Markdown table of the counts, with the names of the two builds as column context.
    #[must_use]
    pub fn to_markdown(&self, a_name: &str, b_name: &str) -> String {
        let mut text = String::new();
        let _ = writeln!(text, "| Kind | Identical | Same signature, other metadata differs | Changed | Only in {a_name} | Only in {b_name} |");
        let _ = writeln!(text, "| --- | ---: | ---: | ---: | ---: | ---: |");
        let mut total = KindCounts::default();
        for (kind, c) in &self.by_kind {
            let _ = writeln!(text, "| {kind} | {} | {} | {} | {} | {} |", c.identical, c.same_signature, c.changed, c.only_a, c.only_b);
            total.identical += c.identical;
            total.same_signature += c.same_signature;
            total.changed += c.changed;
            total.only_a += c.only_a;
            total.only_b += c.only_b;
        }
        let _ = writeln!(
            text,
            "| **all** | **{}** | **{}** | **{}** | **{}** | **{}** |",
            total.identical, total.same_signature, total.changed, total.only_a, total.only_b
        );
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(items: &[(&str, &str)]) -> Surface {
        let entries: Vec<String> = items.iter().map(|(id, hash)| format!(r#"{{"id":"{id}","hash":"{hash}"}}"#)).collect();
        Surface::from_json(&format!(r#"{{"schema":2,"hooks":[{}]}}"#, entries.join(","))).unwrap()
    }

    #[test]
    fn classifies_identical_changed_and_missing() {
        let a = surface(&[("hook:x", "1"), ("hook:y", "2"), ("hook:only_a", "3")]);
        let b = surface(&[("hook:x", "1"), ("hook:y", "9"), ("hook:only_b", "4")]);
        let result = compare(&a, &b);
        assert_eq!(result.identical, vec!["hook:x"]);
        assert_eq!(result.changed, vec!["hook:y"]);
        assert_eq!(result.only_a, vec!["hook:only_a"]);
        assert_eq!(result.only_b, vec!["hook:only_b"]);
        assert_eq!(result.by_kind["hook"], KindCounts { identical: 1, same_signature: 0, changed: 1, only_a: 1, only_b: 1 });
    }

    #[test]
    fn comparing_a_surface_with_itself_is_all_identical() {
        let a = surface(&[("hook:x", "1"), ("method:T::m", "2")]);
        let result = compare(&a, &a);
        assert_eq!(result.identical.len(), 2);
        assert!(result.changed.is_empty() && result.only_a.is_empty() && result.only_b.is_empty());
    }

    #[test]
    fn markdown_has_a_total_row() {
        let a = surface(&[("hook:x", "1")]);
        let text = compare(&a, &a).to_markdown("A", "B");
        assert!(text.contains("| hook | 1 | 0 | 0 | 0 | 0 |"));
        assert!(text.contains("| **all** | **1** | **0** | **0** | **0** | **0** |"));
    }

    fn with_signature(hash: &str, signature: &str) -> Surface {
        Surface::from_json(&format!(
            r#"{{"handles":[{{"id":"handle:A::m","hash":"{hash}","signature":"{signature}"}}]}}"#
        ))
        .unwrap()
    }

    #[test]
    fn a_different_hash_with_the_same_signature_is_metadata_only() {
        let result = compare(&with_signature("1", "fn m()"), &with_signature("2", "fn m()"));
        assert_eq!(result.same_signature, vec!["handle:A::m"]);
        assert!(result.changed.is_empty() && result.identical.is_empty());
    }

    #[test]
    fn a_different_signature_is_a_change() {
        let result = compare(&with_signature("1", "fn m()"), &with_signature("2", "fn m(_: u8)"));
        assert_eq!(result.changed, vec!["handle:A::m"]);
        assert!(result.same_signature.is_empty());
    }
}
