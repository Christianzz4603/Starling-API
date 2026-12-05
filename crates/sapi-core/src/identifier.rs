//! Namespaced identifiers such as `minecraft:stone`, the name every registry entry, block, item
//! and event channel is known by.
//!
//! The rules follow the ones Minecraft uses: a namespace of `a-z 0-9 _ - .` and a path of those
//! plus `/`, both non-empty once the namespace default is applied.

use std::fmt;
use std::str::FromStr;

/// The namespace used when a string names none, as in `stone` for `minecraft:stone`.
pub const DEFAULT_NAMESPACE: &str = "minecraft";

/// Why a string is not an [`Identifier`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IdentifierError {
    /// The namespace is empty (as in `:path`) or holds a character that is not allowed.
    Namespace(String),
    /// The path is empty or holds a character that is not allowed.
    Path(String),
}

impl fmt::Display for IdentifierError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Namespace(s) => write!(f, "invalid namespace `{s}`: use a-z 0-9 _ - ."),
            Self::Path(s) => write!(f, "invalid path `{s}`: use a-z 0-9 _ - . /"),
        }
    }
}

impl std::error::Error for IdentifierError {}

fn namespace_ok(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.'))
}

fn path_ok(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.' | b'/'))
}

/// A `namespace:path` name, checked when it is made and held as one string.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Identifier {
    full: Box<str>,
    colon: usize,
}

impl Identifier {
    /// Builds an identifier from its two parts.
    pub fn new(namespace: &str, path: &str) -> Result<Self, IdentifierError> {
        if !namespace_ok(namespace) {
            return Err(IdentifierError::Namespace(namespace.to_owned()));
        }
        if !path_ok(path) {
            return Err(IdentifierError::Path(path.to_owned()));
        }
        Ok(Self {
            full: format!("{namespace}:{path}").into_boxed_str(),
            colon: namespace.len(),
        })
    }

    /// Parses `namespace:path`, or `path` alone, which takes [`DEFAULT_NAMESPACE`].
    pub fn parse(text: &str) -> Result<Self, IdentifierError> {
        match text.split_once(':') {
            Some((namespace, path)) => Self::new(namespace, path),
            None => Self::new(DEFAULT_NAMESPACE, text),
        }
    }

    /// The part before the colon.
    #[must_use]
    pub fn namespace(&self) -> &str {
        &self.full[..self.colon]
    }

    /// The part after the colon.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.full[self.colon + 1..]
    }

    /// The whole `namespace:path` text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.full
    }
}

impl fmt::Display for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.full)
    }
}

impl fmt::Debug for Identifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Identifier({})", self.full)
    }
}

impl FromStr for Identifier {
    type Err = IdentifierError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_splits_a_full_name() {
        let id = Identifier::parse("sapi:blocks/ruby_ore").unwrap();
        assert_eq!((id.namespace(), id.path()), ("sapi", "blocks/ruby_ore"));
        assert_eq!(id.to_string(), "sapi:blocks/ruby_ore");
    }

    #[test]
    fn a_bare_path_takes_the_default_namespace() {
        let id: Identifier = "stone".parse().unwrap();
        assert_eq!(id.as_str(), "minecraft:stone");
    }

    #[test]
    fn it_refuses_what_minecraft_refuses() {
        assert_eq!(
            Identifier::parse(":stone"),
            Err(IdentifierError::Namespace(String::new()))
        );
        assert_eq!(
            Identifier::parse("Mod:stone"),
            Err(IdentifierError::Namespace("Mod".into()))
        );
        assert_eq!(
            Identifier::parse("mod:"),
            Err(IdentifierError::Path(String::new()))
        );
        assert_eq!(
            Identifier::parse("mod:Stone"),
            Err(IdentifierError::Path("Stone".into()))
        );
        assert_eq!(
            Identifier::parse("a:b:c"),
            Err(IdentifierError::Path("b:c".into()))
        );
        assert!(Identifier::parse("").is_err());
    }

    #[test]
    fn a_slash_is_allowed_in_the_path_only() {
        assert!(Identifier::new("mod", "a/b").is_ok());
        assert!(Identifier::new("mo/d", "a").is_err());
    }

    #[test]
    fn equal_names_are_equal_whichever_way_they_were_made() {
        assert_eq!(
            Identifier::parse("stone").unwrap(),
            Identifier::new("minecraft", "stone").unwrap()
        );
    }
}
