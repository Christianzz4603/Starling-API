//! Registries: tables of things (blocks, items, entity kinds, a mod's own data) that are known by
//! an [`Identifier`].
//!
//! A [`RegistryBuilder`] takes entries while the game starts up. [`RegistryBuilder::freeze`] turns it
//! into a [`Registry`], which cannot change, so reads take no lock. Each entry also gets a dense
//! [`RawId`] (its position in registration order) that is cheap to store and compare.
//!
//! This is the backend-neutral table only. It does not talk to a game: making an entry appear in
//! Starling or Sunrise is the adapter's job.

use sapi_core::Identifier;
use std::fmt;

/// An entry's position in registration order. Stable for one run, not across runs or mod sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RawId(pub u32);

/// Why a registry refused an entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    /// The identifier is already registered in this registry.
    Duplicate {
        /// The registry's name.
        registry: String,
        /// The identifier that is taken.
        id: String,
    },
    /// The registry holds more entries than a [`RawId`] can number.
    Full {
        /// The registry's name.
        registry: String,
    },
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate { registry, id } => {
                write!(f, "`{id}` is already registered in {registry}")
            }
            Self::Full { registry } => write!(f, "{registry} is full"),
        }
    }
}

impl std::error::Error for RegistryError {}

/// A registry that is still being filled.
#[derive(Debug)]
pub struct RegistryBuilder<T> {
    name: Identifier,
    entries: Vec<(Identifier, T)>,
}

impl<T> RegistryBuilder<T> {
    /// An empty registry called `name`, such as `minecraft:block`.
    #[must_use]
    pub fn new(name: Identifier) -> Self {
        Self {
            name,
            entries: Vec::new(),
        }
    }

    /// Adds an entry and returns its [`RawId`], or refuses an identifier that is already there.
    ///
    /// Checking for a duplicate is a linear scan, which is fine while the game starts; the
    /// frozen registry is the fast one.
    pub fn register(&mut self, id: Identifier, value: T) -> Result<RawId, RegistryError> {
        if self.entries.iter().any(|(known, _)| *known == id) {
            return Err(RegistryError::Duplicate {
                registry: self.name.to_string(),
                id: id.to_string(),
            });
        }
        let raw = u32::try_from(self.entries.len()).map_err(|_| RegistryError::Full {
            registry: self.name.to_string(),
        })?;
        self.entries.push((id, value));
        Ok(RawId(raw))
    }

    /// How many entries have been added.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing has been added.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Ends registration. The result answers lookups by identifier and by [`RawId`] without locks.
    #[must_use]
    pub fn freeze(self) -> Registry<T> {
        let mut by_name: Vec<u32> = (0..self.entries.len() as u32).collect();
        by_name.sort_unstable_by(|a, b| {
            self.entries[*a as usize]
                .0
                .cmp(&self.entries[*b as usize].0)
        });
        Registry {
            name: self.name,
            entries: self.entries.into_boxed_slice(),
            by_name: by_name.into_boxed_slice(),
        }
    }
}

/// A frozen registry. Names are stored once; lookup by name is a binary search over a sorted index.
#[derive(Debug)]
pub struct Registry<T> {
    name: Identifier,
    entries: Box<[(Identifier, T)]>,
    by_name: Box<[u32]>,
}

impl<T> Registry<T> {
    /// The registry's own name.
    #[must_use]
    pub fn name(&self) -> &Identifier {
        &self.name
    }

    /// How many entries it holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether it holds nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The [`RawId`] of `id`, if registered.
    #[must_use]
    pub fn raw_id(&self, id: &Identifier) -> Option<RawId> {
        self.by_name
            .binary_search_by(|raw| self.entries[*raw as usize].0.cmp(id))
            .ok()
            .map(|at| RawId(self.by_name[at]))
    }

    /// The entry named `id`.
    #[must_use]
    pub fn get(&self, id: &Identifier) -> Option<&T> {
        self.raw_id(id).and_then(|raw| self.get_by_raw(raw))
    }

    /// The entry at `raw`.
    #[must_use]
    pub fn get_by_raw(&self, raw: RawId) -> Option<&T> {
        self.entries.get(raw.0 as usize).map(|(_, value)| value)
    }

    /// The identifier at `raw`.
    #[must_use]
    pub fn id_of(&self, raw: RawId) -> Option<&Identifier> {
        self.entries.get(raw.0 as usize).map(|(id, _)| id)
    }

    /// Whether `id` is registered.
    #[must_use]
    pub fn contains(&self, id: &Identifier) -> bool {
        self.raw_id(id).is_some()
    }

    /// Every entry, in registration order.
    pub fn iter(&self) -> impl Iterator<Item = (RawId, &Identifier, &T)> {
        self.entries
            .iter()
            .enumerate()
            .map(|(raw, (id, value))| (RawId(raw as u32), id, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(text: &str) -> Identifier {
        Identifier::parse(text).unwrap()
    }

    fn filled() -> Registry<&'static str> {
        let mut builder = RegistryBuilder::new(id("sapi:test"));
        for (name, value) in [("zeta", "Z"), ("alpha", "A"), ("mid", "M")] {
            builder.register(id(name), value).unwrap();
        }
        builder.freeze()
    }

    #[test]
    fn entries_get_ids_in_registration_order() {
        let registry = filled();
        let order: Vec<_> = registry
            .iter()
            .map(|(raw, id, v)| (raw.0, id.to_string(), *v))
            .collect();
        assert_eq!(
            order,
            vec![
                (0, "minecraft:zeta".into(), "Z"),
                (1, "minecraft:alpha".into(), "A"),
                (2, "minecraft:mid".into(), "M")
            ]
        );
    }

    #[test]
    fn lookup_by_name_finds_every_entry_whatever_the_order() {
        let registry = filled();
        assert_eq!(registry.get(&id("alpha")), Some(&"A"));
        assert_eq!(registry.raw_id(&id("zeta")), Some(RawId(0)));
        assert_eq!(registry.raw_id(&id("mid")), Some(RawId(2)));
        assert_eq!(registry.get(&id("missing")), None);
        assert!(registry.contains(&id("mid")));
    }

    #[test]
    fn lookup_by_raw_id_and_back() {
        let registry = filled();
        assert_eq!(registry.get_by_raw(RawId(1)), Some(&"A"));
        assert_eq!(
            registry.id_of(RawId(1)).map(Identifier::as_str),
            Some("minecraft:alpha")
        );
        assert_eq!(registry.get_by_raw(RawId(3)), None);
    }

    #[test]
    fn a_duplicate_is_refused_and_leaves_the_registry_unchanged() {
        let mut builder = RegistryBuilder::new(id("sapi:test"));
        builder.register(id("a"), 1).unwrap();
        let error = builder.register(id("a"), 2).unwrap_err();
        assert_eq!(
            error,
            RegistryError::Duplicate {
                registry: "sapi:test".into(),
                id: "minecraft:a".into()
            }
        );
        assert_eq!(
            error.to_string(),
            "`minecraft:a` is already registered in sapi:test"
        );
        assert_eq!(builder.len(), 1);
        assert_eq!(builder.freeze().get(&id("a")), Some(&1));
    }

    #[test]
    fn an_empty_registry_answers_nothing() {
        let registry = RegistryBuilder::<u8>::new(id("sapi:empty")).freeze();
        assert!(registry.is_empty());
        assert_eq!(registry.get(&id("a")), None);
        assert_eq!(registry.iter().count(), 0);
    }

    #[test]
    fn many_entries_stay_findable() {
        let mut builder = RegistryBuilder::new(id("sapi:many"));
        for n in (0..500).rev() {
            builder
                .register(Identifier::new("mod", &format!("e{n}")).unwrap(), n)
                .unwrap();
        }
        let registry = builder.freeze();
        for n in 0..500 {
            assert_eq!(
                registry.get(&Identifier::new("mod", &format!("e{n}")).unwrap()),
                Some(&n)
            );
        }
    }
}
