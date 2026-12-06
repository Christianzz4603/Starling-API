//! Settings for mods: a schema of typed entries with defaults and limits, a loader for a simple
//! text file, and a writer that produces the same file.
//!
//! Loading never fails a game start. A line that is unknown, malformed or out of range is reported
//! as a [`Warning`] and the entry keeps its default, so an old or hand-edited file cannot stop a
//! mod from loading. The file is `key = value` lines; `#` starts a comment; text is in double quotes.
//!
//! This crate reads and writes text only. Where the file lives on disk is the caller's choice.

use std::fmt::{self, Write as _};

/// What an entry holds, with its default and limits.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// `true` or `false`.
    Bool(bool),
    /// A whole number in `min..=max`.
    Int {
        /// Value when the file says nothing.
        default: i64,
        /// Smallest accepted value.
        min: i64,
        /// Largest accepted value.
        max: i64,
    },
    /// A decimal number in `min..=max`.
    Float {
        /// Value when the file says nothing.
        default: f64,
        /// Smallest accepted value.
        min: f64,
        /// Largest accepted value.
        max: f64,
    },
    /// Free text.
    Text(String),
    /// One of a fixed list of words.
    Choice {
        /// Value when the file says nothing; must be in `options`.
        default: String,
        /// The accepted words.
        options: Vec<String>,
    },
}

/// A value an entry holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// A boolean.
    Bool(bool),
    /// A whole number.
    Int(i64),
    /// A decimal number.
    Float(f64),
    /// Text, or the chosen word of a [`Kind::Choice`].
    Text(String),
}

/// One setting: its key, an explanation for the file, and its type.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Lowercase letters, digits, `_` and `.`.
    pub key: String,
    /// Written above the entry in the file.
    pub doc: String,
    /// The type, default and limits.
    pub kind: Kind,
}

impl Entry {
    /// A boolean setting.
    #[must_use]
    pub fn bool(key: &str, doc: &str, default: bool) -> Self {
        Self::new(key, doc, Kind::Bool(default))
    }

    /// A whole-number setting.
    #[must_use]
    pub fn int(key: &str, doc: &str, default: i64, min: i64, max: i64) -> Self {
        Self::new(key, doc, Kind::Int { default, min, max })
    }

    /// A decimal setting.
    #[must_use]
    pub fn float(key: &str, doc: &str, default: f64, min: f64, max: f64) -> Self {
        Self::new(key, doc, Kind::Float { default, min, max })
    }

    /// A text setting.
    #[must_use]
    pub fn text(key: &str, doc: &str, default: &str) -> Self {
        Self::new(key, doc, Kind::Text(default.to_owned()))
    }

    /// A setting that takes one of `options`.
    #[must_use]
    pub fn choice(key: &str, doc: &str, default: &str, options: &[&str]) -> Self {
        let options = options.iter().map(|o| (*o).to_owned()).collect();
        Self::new(
            key,
            doc,
            Kind::Choice {
                default: default.to_owned(),
                options,
            },
        )
    }

    fn new(key: &str, doc: &str, kind: Kind) -> Self {
        Self {
            key: key.to_owned(),
            doc: doc.to_owned(),
            kind,
        }
    }

    fn default_value(&self) -> Value {
        match &self.kind {
            Kind::Bool(d) => Value::Bool(*d),
            Kind::Int { default, .. } => Value::Int(*default),
            Kind::Float { default, .. } => Value::Float(*default),
            Kind::Text(d) | Kind::Choice { default: d, .. } => Value::Text(d.clone()),
        }
    }

    /// Whether `value` is the right type and inside this entry's limits.
    fn check(&self, value: &Value) -> Result<(), String> {
        match (&self.kind, value) {
            (Kind::Bool(_), Value::Bool(_)) | (Kind::Text(_), Value::Text(_)) => Ok(()),
            (Kind::Int { min, max, .. }, Value::Int(v)) if (*min..=*max).contains(v) => Ok(()),
            (Kind::Int { min, max, .. }, Value::Int(v)) => {
                Err(format!("{v} is outside {min}..={max}"))
            }
            (Kind::Float { min, max, .. }, Value::Float(v))
                if v.is_finite() && (*min..=*max).contains(v) =>
            {
                Ok(())
            }
            (Kind::Float { min, max, .. }, Value::Float(v)) => {
                Err(format!("{v} is outside {min}..={max}"))
            }
            (Kind::Choice { options, .. }, Value::Text(v)) if options.contains(v) => Ok(()),
            (Kind::Choice { options, .. }, Value::Text(v)) => {
                Err(format!("`{v}` is not one of {}", options.join(", ")))
            }
            _ => Err("wrong type of value".to_owned()),
        }
    }
}

/// Why a schema or a change was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigError {
    /// Two entries share a key.
    DuplicateKey(String),
    /// A key is empty or has a character outside `a-z 0-9 _ .`.
    BadKey(String),
    /// An entry's default is outside its own limits.
    BadDefault {
        /// The entry's key.
        key: String,
        /// What is wrong.
        reason: String,
    },
    /// No entry has this key.
    UnknownKey(String),
    /// The value is the wrong type or out of range.
    BadValue {
        /// The entry's key.
        key: String,
        /// What is wrong.
        reason: String,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateKey(k) => write!(f, "key `{k}` is defined twice"),
            Self::BadKey(k) => write!(f, "key `{k}` must use only a-z 0-9 _ ."),
            Self::BadDefault { key, reason } => write!(f, "default of `{key}`: {reason}"),
            Self::UnknownKey(k) => write!(f, "no setting called `{k}`"),
            Self::BadValue { key, reason } => write!(f, "`{key}`: {reason}"),
        }
    }
}

impl std::error::Error for ConfigError {}

/// A problem found while loading a file. The entry it concerns keeps its default.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    /// The 1-based line number.
    pub line: usize,
    /// What was wrong.
    pub message: String,
}

/// The settings a mod offers, checked when it is made.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    entries: Vec<Entry>,
}

impl Spec {
    /// Builds a schema, refusing duplicate or malformed keys and defaults outside their limits.
    pub fn new(entries: Vec<Entry>) -> Result<Self, ConfigError> {
        for (at, entry) in entries.iter().enumerate() {
            let key = &entry.key;
            if key.is_empty()
                || !key
                    .bytes()
                    .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.'))
            {
                return Err(ConfigError::BadKey(key.clone()));
            }
            if entries[..at].iter().any(|e| e.key == *key) {
                return Err(ConfigError::DuplicateKey(key.clone()));
            }
            entry
                .check(&entry.default_value())
                .map_err(|reason| ConfigError::BadDefault {
                    key: key.clone(),
                    reason,
                })?;
        }
        Ok(Self { entries })
    }

    /// The entries, in the order given.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
}

/// The current values of a [`Spec`].
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    spec: Spec,
    values: Vec<Value>,
}

impl Config {
    /// Every entry at its default.
    #[must_use]
    pub fn new(spec: Spec) -> Self {
        let values = spec.entries.iter().map(Entry::default_value).collect();
        Self { spec, values }
    }

    fn index(&self, key: &str) -> Option<usize> {
        self.spec.entries.iter().position(|e| e.key == key)
    }

    /// The value of `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.index(key).map(|at| &self.values[at])
    }

    /// The boolean `key`.
    #[must_use]
    pub fn bool(&self, key: &str) -> Option<bool> {
        match self.get(key) {
            Some(Value::Bool(v)) => Some(*v),
            _ => None,
        }
    }

    /// The whole-number `key`.
    #[must_use]
    pub fn int(&self, key: &str) -> Option<i64> {
        match self.get(key) {
            Some(Value::Int(v)) => Some(*v),
            _ => None,
        }
    }

    /// The decimal `key`.
    #[must_use]
    pub fn float(&self, key: &str) -> Option<f64> {
        match self.get(key) {
            Some(Value::Float(v)) => Some(*v),
            _ => None,
        }
    }

    /// The text or choice `key`.
    #[must_use]
    pub fn text(&self, key: &str) -> Option<&str> {
        match self.get(key) {
            Some(Value::Text(v)) => Some(v),
            _ => None,
        }
    }

    /// Changes `key`, refusing a wrong type or an out-of-range value and leaving it unchanged.
    pub fn set(&mut self, key: &str, value: Value) -> Result<(), ConfigError> {
        let at = self
            .index(key)
            .ok_or_else(|| ConfigError::UnknownKey(key.to_owned()))?;
        self.spec.entries[at]
            .check(&value)
            .map_err(|reason| ConfigError::BadValue {
                key: key.to_owned(),
                reason,
            })?;
        self.values[at] = value;
        Ok(())
    }

    /// Reads `text`, starting from defaults. Problems become warnings and never stop the load.
    #[must_use]
    pub fn load(spec: Spec, text: &str) -> (Self, Vec<Warning>) {
        let mut config = Self::new(spec);
        let mut warnings = Vec::new();
        let mut seen: Vec<usize> = Vec::new();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut warn = |message: String| {
                warnings.push(Warning {
                    line: n + 1,
                    message,
                })
            };
            let Some((key, rest)) = line.split_once('=') else {
                warn("expected `key = value`".to_owned());
                continue;
            };
            let key = key.trim();
            let Some(at) = config.index(key) else {
                warn(format!("unknown setting `{key}` ignored"));
                continue;
            };
            let entry = &config.spec.entries[at];
            let parsed = parse_value(&entry.kind, rest).and_then(|v| entry.check(&v).map(|()| v));
            match parsed {
                Ok(value) => {
                    if seen.contains(&at) {
                        warn(format!("`{key}` is set twice; the later value is used"));
                    }
                    seen.push(at);
                    config.values[at] = value;
                }
                Err(reason) => warn(format!("`{key}`: {reason}; default kept")),
            }
        }
        (config, warnings)
    }

    /// The file text: every entry with its explanation and current value, in schema order.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for (entry, value) in self.spec.entries.iter().zip(&self.values) {
            for line in entry.doc.lines() {
                let _ = writeln!(out, "# {line}");
            }
            if let Some(range) = describe(&entry.kind) {
                let _ = writeln!(out, "# {range}");
            }
            let _ = writeln!(out, "{} = {}\n", entry.key, render(value));
        }
        out
    }
}

fn describe(kind: &Kind) -> Option<String> {
    match kind {
        Kind::Int { default, min, max } => Some(format!("default {default}, range {min} to {max}")),
        Kind::Float { default, min, max } => {
            Some(format!("default {default:?}, range {min:?} to {max:?}"))
        }
        Kind::Bool(default) => Some(format!("default {default}")),
        Kind::Choice { default, options } => {
            Some(format!("default {default}, one of: {}", options.join(", ")))
        }
        Kind::Text(_) => None,
    }
}

fn render(value: &Value) -> String {
    match value {
        Value::Bool(v) => v.to_string(),
        Value::Int(v) => v.to_string(),
        Value::Float(v) => format!("{v:?}"),
        Value::Text(v) => {
            let mut out = String::from("\"");
            for c in v.chars() {
                match c {
                    '"' => out.push_str("\\\""),
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    c => out.push(c),
                }
            }
            out.push('"');
            out
        }
    }
}

fn parse_value(kind: &Kind, rest: &str) -> Result<Value, String> {
    let rest = rest.trim();
    match kind {
        Kind::Bool(_) => match rest {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            other => Err(format!("`{other}` is not true or false")),
        },
        Kind::Int { .. } => rest
            .parse()
            .map(Value::Int)
            .map_err(|_| format!("`{rest}` is not a whole number")),
        Kind::Float { .. } => rest
            .parse()
            .map(Value::Float)
            .map_err(|_| format!("`{rest}` is not a number")),
        Kind::Text(_) => parse_quoted(rest).map(Value::Text),
        Kind::Choice { .. } => if rest.starts_with('"') {
            parse_quoted(rest)
        } else {
            Ok(rest.to_owned())
        }
        .map(Value::Text),
    }
}

fn parse_quoted(rest: &str) -> Result<String, String> {
    let body = rest
        .strip_prefix('"')
        .ok_or("text must be in double quotes")?;
    let mut out = String::new();
    let mut chars = body.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => {
                let after = body[at + 1..].trim();
                return if after.is_empty() || after.starts_with('#') {
                    Ok(out)
                } else {
                    Err("unexpected text after the closing quote".to_owned())
                };
            }
            '\\' => match chars.next() {
                Some((_, '"')) => out.push('"'),
                Some((_, '\\')) => out.push('\\'),
                Some((_, 'n')) => out.push('\n'),
                _ => return Err("unknown escape in text".to_owned()),
            },
            c => out.push(c),
        }
    }
    Err("text is not closed".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Spec {
        Spec::new(vec![
            Entry::bool("fast", "Turns on the fast path.", true),
            Entry::int("distance", "How far to look.\nIn chunks.", 8, 2, 32),
            Entry::float("scale", "A multiplier.", 1.0, 0.25, 2.0),
            Entry::text("name", "A label.", "default name"),
            Entry::choice("mode", "How to work.", "auto", &["auto", "low", "high"]),
        ])
        .unwrap()
    }

    #[test]
    fn a_new_config_holds_the_defaults() {
        let c = Config::new(spec());
        assert_eq!(
            (c.bool("fast"), c.int("distance"), c.float("scale")),
            (Some(true), Some(8), Some(1.0))
        );
        assert_eq!(
            (c.text("name"), c.text("mode")),
            (Some("default name"), Some("auto"))
        );
        assert_eq!(
            c.int("fast"),
            None,
            "a getter of the wrong type finds nothing"
        );
        assert_eq!(c.bool("missing"), None);
    }

    #[test]
    fn a_file_overrides_defaults_and_ignores_comments() {
        let text = "# my settings\n\nfast = false   \ndistance = 16\nscale = 1.5\nname = \"Ruby\" # trailing\nmode = high\n";
        let (c, warnings) = Config::load(spec(), text);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            (c.bool("fast"), c.int("distance"), c.float("scale")),
            (Some(false), Some(16), Some(1.5))
        );
        assert_eq!(
            (c.text("name"), c.text("mode")),
            (Some("Ruby"), Some("high"))
        );
    }

    #[test]
    fn bad_lines_warn_and_keep_the_default() {
        let text = "distance = 99\nfast = maybe\nscale = abc\nmode = turbo\nwhat\nold_setting = 1\nname = Ruby\n";
        let (c, warnings) = Config::load(spec(), text);
        assert_eq!(
            (c.int("distance"), c.bool("fast"), c.float("scale")),
            (Some(8), Some(true), Some(1.0))
        );
        assert_eq!(
            (c.text("mode"), c.text("name")),
            (Some("auto"), Some("default name"))
        );
        let lines: Vec<usize> = warnings.iter().map(|w| w.line).collect();
        assert_eq!(lines, [1, 2, 3, 4, 5, 6, 7]);
        assert!(
            warnings[0].message.contains("99 is outside 2..=32"),
            "{}",
            warnings[0].message
        );
        assert!(warnings[5].message.contains("unknown setting"));
    }

    #[test]
    fn a_repeated_key_uses_the_later_value_and_says_so() {
        let (c, warnings) = Config::load(spec(), "distance = 4\ndistance = 6\n");
        assert_eq!(c.int("distance"), Some(6));
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].line, 2);
    }

    #[test]
    fn written_text_loads_back_to_the_same_values_with_no_warnings() {
        let mut c = Config::new(spec());
        c.set("fast", Value::Bool(false)).unwrap();
        c.set("distance", Value::Int(31)).unwrap();
        c.set("scale", Value::Float(0.25)).unwrap();
        c.set(
            "name",
            Value::Text("a \"quoted\" \\ name\nwith a line".into()),
        )
        .unwrap();
        c.set("mode", Value::Text("low".into())).unwrap();
        let text = c.to_text();
        assert!(
            text.contains(
                "# How far to look.\n# In chunks.\n# default 8, range 2 to 32\ndistance = 31\n"
            ),
            "{text}"
        );
        let (back, warnings) = Config::load(spec(), &text);
        assert!(warnings.is_empty(), "{warnings:?}\n{text}");
        assert_eq!(back, c);
    }

    #[test]
    fn set_refuses_what_a_file_would_refuse_and_changes_nothing() {
        let mut c = Config::new(spec());
        assert!(matches!(
            c.set("distance", Value::Int(1)),
            Err(ConfigError::BadValue { .. })
        ));
        assert!(matches!(
            c.set("distance", Value::Bool(true)),
            Err(ConfigError::BadValue { .. })
        ));
        assert!(matches!(
            c.set("mode", Value::Text("turbo".into())),
            Err(ConfigError::BadValue { .. })
        ));
        assert!(matches!(
            c.set("scale", Value::Float(f64::NAN)),
            Err(ConfigError::BadValue { .. })
        ));
        assert_eq!(
            c.set("nope", Value::Int(1)),
            Err(ConfigError::UnknownKey("nope".into()))
        );
        assert_eq!(c, Config::new(spec()));
    }

    #[test]
    fn a_bad_schema_is_refused() {
        let dup = Spec::new(vec![
            Entry::bool("a", "", true),
            Entry::bool("a", "", false),
        ]);
        assert_eq!(dup, Err(ConfigError::DuplicateKey("a".into())));
        assert_eq!(
            Spec::new(vec![Entry::bool("Bad Key", "", true)]),
            Err(ConfigError::BadKey("Bad Key".into()))
        );
        assert_eq!(
            Spec::new(vec![Entry::bool("", "", true)]),
            Err(ConfigError::BadKey(String::new()))
        );
        assert!(matches!(
            Spec::new(vec![Entry::int("n", "", 50, 0, 10)]),
            Err(ConfigError::BadDefault { .. })
        ));
        assert!(matches!(
            Spec::new(vec![Entry::choice("c", "", "x", &["a", "b"])]),
            Err(ConfigError::BadDefault { .. })
        ));
    }

    #[test]
    fn unfinished_or_malformed_text_values_warn() {
        for bad in [
            "name = \"open",
            "name = \"a\" tail",
            "name = \"bad \\q escape\"",
        ] {
            let (c, warnings) = Config::load(spec(), bad);
            assert_eq!(c.text("name"), Some("default name"), "{bad}");
            assert_eq!(warnings.len(), 1, "{bad}");
        }
    }
}
