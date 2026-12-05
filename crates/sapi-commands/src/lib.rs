//! Command trees in the style of Brigadier: literals and typed arguments, a permission level per
//! node, and a handler where a command may end.
//!
//! This crate parses and runs commands for any *source* (a player, the console, a command block)
//! that can state its permission level. It does not talk to a game: adding the tree to Starling's or
//! Sunrise's own command system is the adapter's job.
//!
//! ```
//! use sapi_commands::{argument, literal, ArgType, Dispatcher, Source};
//!
//! struct Player(u8);
//! impl Source for Player {
//!     fn permission_level(&self) -> u8 { self.0 }
//! }
//!
//! let mut commands = Dispatcher::<Player>::new();
//! commands
//!     .register(literal("heal").then(argument("amount", ArgType::int(1, 20)).executes(|_, args| {
//!         Ok(args.int("amount").unwrap() as i32)
//!     })))
//!     .unwrap();
//! assert_eq!(commands.execute(&Player(0), "heal 5"), Ok(5));
//! ```

use sapi_core::Identifier;
use std::fmt;

/// Whoever runs a command.
pub trait Source {
    /// The source's permission level; a node needing more than this is hidden from it.
    fn permission_level(&self) -> u8;
}

/// What an argument node accepts.
#[derive(Clone, Debug, PartialEq)]
pub enum ArgType {
    /// A whole number in `min..=max`.
    Int {
        /// Smallest accepted value.
        min: i64,
        /// Largest accepted value.
        max: i64,
    },
    /// A decimal number in `min..=max`.
    Float {
        /// Smallest accepted value.
        min: f64,
        /// Largest accepted value.
        max: f64,
    },
    /// `true` or `false`.
    Bool,
    /// One word, with no spaces.
    Word,
    /// One word, or text in double quotes (`\"` and `\\` are escapes).
    Text,
    /// The rest of the input, spaces included.
    Greedy,
    /// A `namespace:path` identifier.
    Identifier,
}

impl ArgType {
    /// A whole number in `min..=max`.
    #[must_use]
    pub fn int(min: i64, max: i64) -> Self {
        Self::Int { min, max }
    }

    /// A decimal number in `min..=max`.
    #[must_use]
    pub fn float(min: f64, max: f64) -> Self {
        Self::Float { min, max }
    }
}

/// A parsed argument.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// From [`ArgType::Int`].
    Int(i64),
    /// From [`ArgType::Float`].
    Float(f64),
    /// From [`ArgType::Bool`].
    Bool(bool),
    /// From [`ArgType::Word`], [`ArgType::Text`] or [`ArgType::Greedy`].
    Text(String),
    /// From [`ArgType::Identifier`].
    Id(Identifier),
}

/// The arguments a command was given, by name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Args(Vec<(String, Value)>);

impl Args {
    /// The argument called `name`.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    /// The whole-number argument called `name`.
    #[must_use]
    pub fn int(&self, name: &str) -> Option<i64> {
        match self.get(name) {
            Some(Value::Int(v)) => Some(*v),
            _ => None,
        }
    }

    /// The decimal argument called `name`.
    #[must_use]
    pub fn float(&self, name: &str) -> Option<f64> {
        match self.get(name) {
            Some(Value::Float(v)) => Some(*v),
            _ => None,
        }
    }

    /// The boolean argument called `name`.
    #[must_use]
    pub fn bool(&self, name: &str) -> Option<bool> {
        match self.get(name) {
            Some(Value::Bool(v)) => Some(*v),
            _ => None,
        }
    }

    /// The text argument called `name`.
    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name) {
            Some(Value::Text(v)) => Some(v),
            _ => None,
        }
    }

    /// The identifier argument called `name`.
    #[must_use]
    pub fn id(&self, name: &str) -> Option<&Identifier> {
        match self.get(name) {
            Some(Value::Id(v)) => Some(v),
            _ => None,
        }
    }
}

/// Why a command did not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandError {
    /// No command, or no continuation, matches the input.
    Unknown(String),
    /// The input ends where the command needs more.
    Incomplete,
    /// An argument did not parse or was out of range.
    BadArgument {
        /// The argument's name.
        name: String,
        /// What was wrong with it.
        reason: String,
    },
    /// Input remains after a command that takes no more.
    Trailing(String),
    /// The source's permission level is too low.
    Permission,
    /// The handler failed with this message.
    Failed(String),
    /// A root command with this name is already registered.
    Duplicate(String),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(s) => write!(f, "unknown command or argument near `{s}`"),
            Self::Incomplete => f.write_str("incomplete command"),
            Self::BadArgument { name, reason } => write!(f, "argument `{name}`: {reason}"),
            Self::Trailing(s) => write!(f, "unexpected `{s}` after the command"),
            Self::Permission => f.write_str("you do not have permission to use this command"),
            Self::Failed(s) => f.write_str(s),
            Self::Duplicate(s) => write!(f, "command `{s}` is already registered"),
        }
    }
}

impl std::error::Error for CommandError {}

type Handler<S> = Box<dyn Fn(&S, &Args) -> Result<i32, CommandError> + Send + Sync>;

enum Kind {
    Literal(String),
    Argument(String, ArgType),
}

/// One step of a command: a literal word or an argument, with its continuations.
pub struct Node<S> {
    kind: Kind,
    level: u8,
    handler: Option<Handler<S>>,
    children: Vec<Node<S>>,
}

/// A node that matches exactly `name`.
#[must_use]
pub fn literal<S>(name: &str) -> Node<S> {
    Node {
        kind: Kind::Literal(name.to_owned()),
        level: 0,
        handler: None,
        children: Vec::new(),
    }
}

/// A node that parses one value of `ty` and stores it as `name`.
#[must_use]
pub fn argument<S>(name: &str, ty: ArgType) -> Node<S> {
    Node {
        kind: Kind::Argument(name.to_owned(), ty),
        level: 0,
        handler: None,
        children: Vec::new(),
    }
}

impl<S> Node<S> {
    /// Adds a continuation. Literals are tried before arguments, then in the order added.
    #[must_use]
    pub fn then(mut self, child: Node<S>) -> Self {
        self.children.push(child);
        self
    }

    /// Lets the command end here, running `handler`; its `Ok` value is the command's result.
    #[must_use]
    pub fn executes(
        mut self,
        handler: impl Fn(&S, &Args) -> Result<i32, CommandError> + Send + Sync + 'static,
    ) -> Self {
        self.handler = Some(Box::new(handler));
        self
    }

    /// Requires a permission level of at least `level` to use this node and what follows it.
    #[must_use]
    pub fn requires(mut self, level: u8) -> Self {
        self.level = level;
        self
    }

    fn label(&self) -> String {
        match &self.kind {
            Kind::Literal(name) => name.clone(),
            Kind::Argument(name, _) => format!("<{name}>"),
        }
    }
}

/// Reads words from command text.
struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    fn skip_space(&mut self) {
        self.rest = self.rest.trim_start();
    }

    fn at_end(&self) -> bool {
        self.rest.trim_start().is_empty()
    }

    fn word(&mut self) -> &'a str {
        self.skip_space();
        let end = self
            .rest
            .find(char::is_whitespace)
            .unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        word
    }

    fn quoted(&mut self) -> Result<String, String> {
        self.skip_space();
        let Some(body) = self.rest.strip_prefix('"') else {
            return Ok(self.word().to_owned());
        };
        let mut out = String::new();
        let mut chars = body.char_indices();
        while let Some((at, c)) = chars.next() {
            match c {
                '"' => {
                    self.rest = &body[at + 1..];
                    return Ok(out);
                }
                '\\' => match chars.next() {
                    Some((_, e @ ('"' | '\\'))) => out.push(e),
                    _ => return Err("unknown escape in quoted text".to_owned()),
                },
                c => out.push(c),
            }
        }
        Err("quoted text is not closed".to_owned())
    }

    fn greedy(&mut self) -> &'a str {
        self.skip_space();
        std::mem::take(&mut self.rest).trim_end()
    }
}

fn parse_value(ty: &ArgType, cursor: &mut Cursor<'_>) -> Result<Value, String> {
    match ty {
        ArgType::Int { min, max } => {
            let word = cursor.word();
            let v: i64 = word
                .parse()
                .map_err(|_| format!("`{word}` is not a whole number"))?;
            if (*min..=*max).contains(&v) {
                Ok(Value::Int(v))
            } else {
                Err(format!("{v} is outside {min}..={max}"))
            }
        }
        ArgType::Float { min, max } => {
            let word = cursor.word();
            let v: f64 = word
                .parse()
                .map_err(|_| format!("`{word}` is not a number"))?;
            if v.is_finite() && (*min..=*max).contains(&v) {
                Ok(Value::Float(v))
            } else {
                Err(format!("{v} is outside {min}..={max}"))
            }
        }
        ArgType::Bool => match cursor.word() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            other => Err(format!("`{other}` is not true or false")),
        },
        ArgType::Word => match cursor.word() {
            "" => Err("expected a word".to_owned()),
            word => Ok(Value::Text(word.to_owned())),
        },
        ArgType::Text => cursor.quoted().map(Value::Text),
        ArgType::Greedy => match cursor.greedy() {
            "" => Err("expected text".to_owned()),
            text => Ok(Value::Text(text.to_owned())),
        },
        ArgType::Identifier => {
            let word = cursor.word();
            Identifier::parse(word)
                .map(Value::Id)
                .map_err(|e| e.to_string())
        }
    }
}

/// Registers commands and runs them.
pub struct Dispatcher<S> {
    roots: Vec<Node<S>>,
}

impl<S> Default for Dispatcher<S> {
    fn default() -> Self {
        Self { roots: Vec::new() }
    }
}

impl<S: Source> Dispatcher<S> {
    /// An empty dispatcher.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a command. `root` must be a [`literal`], and its name must not be taken.
    pub fn register(&mut self, root: Node<S>) -> Result<(), CommandError> {
        let Kind::Literal(name) = &root.kind else {
            return Err(CommandError::Unknown(
                "a command must start with a literal".to_owned(),
            ));
        };
        if self
            .roots
            .iter()
            .any(|r| matches!(&r.kind, Kind::Literal(n) if n == name))
        {
            return Err(CommandError::Duplicate(name.clone()));
        }
        self.roots.push(root);
        Ok(())
    }

    /// Runs `input` (without a leading slash) as `source`, returning the handler's result.
    pub fn execute(&self, source: &S, input: &str) -> Result<i32, CommandError> {
        let mut cursor = Cursor { rest: input };
        let word = cursor.word();
        let root = self
            .roots
            .iter()
            .find(|r| matches!(&r.kind, Kind::Literal(n) if n == word))
            .ok_or_else(|| CommandError::Unknown(word.to_owned()))?;
        if root.level > source.permission_level() {
            return Err(CommandError::Permission);
        }
        walk(root, source, cursor, &mut Args::default())
    }

    /// Every way to complete a command that `source` may run, such as `heal <amount>`.
    #[must_use]
    pub fn usage(&self, source: &S) -> Vec<String> {
        fn collect<S>(node: &Node<S>, level: u8, path: &str, out: &mut Vec<String>) {
            let path = if path.is_empty() {
                node.label()
            } else {
                format!("{path} {}", node.label())
            };
            if node.handler.is_some() {
                out.push(path.clone());
            }
            for child in node.children.iter().filter(|c| c.level <= level) {
                collect(child, level, &path, out);
            }
        }
        let level = source.permission_level();
        let mut out = Vec::new();
        for root in self.roots.iter().filter(|r| r.level <= level) {
            collect(root, level, "", &mut out);
        }
        out.sort();
        out
    }
}

fn walk<S: Source>(
    node: &Node<S>,
    source: &S,
    cursor: Cursor<'_>,
    args: &mut Args,
) -> Result<i32, CommandError> {
    if cursor.at_end() {
        return match &node.handler {
            Some(handler) => handler(source, args),
            None => Err(CommandError::Incomplete),
        };
    }
    let level = source.permission_level();
    let mut best: Option<CommandError> = None;
    let mut note = |error: CommandError| {
        let rank = |e: &CommandError| match e {
            CommandError::Unknown(_) => 0,
            CommandError::Permission => 1,
            _ => 2,
        };
        if best.as_ref().is_none_or(|b| rank(&error) > rank(b)) {
            best = Some(error);
        }
    };
    let literals = node
        .children
        .iter()
        .filter(|c| matches!(c.kind, Kind::Literal(_)));
    let arguments = node
        .children
        .iter()
        .filter(|c| matches!(c.kind, Kind::Argument(..)));
    for child in literals.chain(arguments) {
        let mut next = Cursor { rest: cursor.rest };
        let mark = args.0.len();
        match &child.kind {
            Kind::Literal(name) => {
                if next.word() != name {
                    continue;
                }
            }
            Kind::Argument(name, ty) => match parse_value(ty, &mut next) {
                Ok(value) => args.0.push((name.clone(), value)),
                Err(reason) => {
                    note(CommandError::BadArgument {
                        name: name.clone(),
                        reason,
                    });
                    continue;
                }
            },
        }
        if child.level > level {
            args.0.truncate(mark);
            note(CommandError::Permission);
            continue;
        }
        match walk(child, source, next, args) {
            Err(
                error @ (CommandError::Unknown(_)
                | CommandError::Trailing(_)
                | CommandError::Incomplete),
            ) => {
                args.0.truncate(mark);
                note(error);
            }
            other => return other,
        }
    }
    Err(match best {
        Some(CommandError::Unknown(_)) | None if node.handler.is_some() => {
            CommandError::Trailing(cursor.rest.trim().to_owned())
        }
        Some(error) => error,
        None => CommandError::Unknown(cursor.rest.trim().to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Who(u8);
    impl Source for Who {
        fn permission_level(&self) -> u8 {
            self.0
        }
    }

    fn id(text: &str) -> Identifier {
        Identifier::parse(text).unwrap()
    }

    fn dispatcher() -> Dispatcher<Who> {
        let mut d = Dispatcher::new();
        d.register(
            literal("heal").executes(|_, _| Ok(20)).then(
                argument("amount", ArgType::int(1, 20))
                    .executes(|_, a| Ok(a.int("amount").unwrap() as i32)),
            ),
        )
        .unwrap();
        d.register(
            literal("say").then(
                argument("message", ArgType::Greedy)
                    .executes(|_, a| Ok(a.text("message").unwrap().len() as i32)),
            ),
        )
        .unwrap();
        d.register(
            literal("mode")
                .then(literal("fast").executes(|_, _| Ok(1)))
                .then(argument("name", ArgType::Word).executes(|_, _| Ok(2))),
        )
        .unwrap();
        d.register(literal("ban").requires(3).then(
            argument("who", ArgType::Text).executes(|_, a| Ok(a.text("who").unwrap().len() as i32)),
        ))
        .unwrap();
        d.register(
            literal("give").then(argument("item", ArgType::Identifier).then(
                argument("count", ArgType::int(1, 64)).then(
                    argument("loud", ArgType::Bool).executes(|_, a| {
                        Ok(a.int("count").unwrap() as i32 + i32::from(a.bool("loud").unwrap()))
                    }),
                ),
            )),
        )
        .unwrap();
        d
    }

    #[test]
    fn a_command_can_end_at_the_root_or_after_an_argument() {
        let d = dispatcher();
        assert_eq!(d.execute(&Who(0), "heal"), Ok(20));
        assert_eq!(d.execute(&Who(0), "heal 5"), Ok(5));
        assert_eq!(d.execute(&Who(0), "  heal   7  "), Ok(7));
    }

    #[test]
    fn a_number_out_of_range_or_not_a_number_is_a_bad_argument() {
        let d = dispatcher();
        let bad = |input| match d.execute(&Who(0), input) {
            Err(CommandError::BadArgument { name, reason }) => (name, reason),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            bad("heal 99"),
            ("amount".into(), "99 is outside 1..=20".into())
        );
        assert_eq!(
            bad("heal x"),
            ("amount".into(), "`x` is not a whole number".into())
        );
    }

    #[test]
    fn a_greedy_argument_takes_the_rest_with_its_spaces() {
        assert_eq!(
            dispatcher().execute(&Who(0), "say hello   big world  "),
            Ok("hello   big world".len() as i32)
        );
    }

    #[test]
    fn a_literal_wins_over_an_argument_and_the_argument_is_the_fallback() {
        let d = dispatcher();
        assert_eq!(d.execute(&Who(0), "mode fast"), Ok(1));
        assert_eq!(d.execute(&Who(0), "mode slow"), Ok(2));
    }

    #[test]
    fn quoted_text_keeps_its_spaces_and_unescapes() {
        let d = dispatcher();
        assert_eq!(d.execute(&Who(3), r#"ban "Bob the Great""#), Ok(13));
        assert_eq!(d.execute(&Who(3), r#"ban "say \"hi\"""#), Ok(8));
        assert_eq!(d.execute(&Who(3), "ban Bob"), Ok(3));
        assert!(matches!(
            d.execute(&Who(3), r#"ban "open"#),
            Err(CommandError::BadArgument { .. })
        ));
    }

    #[test]
    fn a_node_needing_more_permission_is_refused() {
        let d = dispatcher();
        assert_eq!(d.execute(&Who(2), "ban Bob"), Err(CommandError::Permission));
        assert_eq!(d.execute(&Who(3), "ban Bob"), Ok(3));
    }

    #[test]
    fn an_unknown_or_unfinished_command_says_so() {
        let d = dispatcher();
        assert_eq!(
            d.execute(&Who(0), "nope"),
            Err(CommandError::Unknown("nope".into()))
        );
        assert_eq!(
            d.execute(&Who(0), "give stone"),
            Err(CommandError::Incomplete)
        );
        assert_eq!(
            d.execute(&Who(0), ""),
            Err(CommandError::Unknown(String::new()))
        );
    }

    #[test]
    fn extra_input_after_a_finished_command_is_reported() {
        let d = dispatcher();
        assert_eq!(
            d.execute(&Who(0), "mode fast now"),
            Err(CommandError::Trailing("now".into()))
        );
    }

    #[test]
    fn arguments_of_several_types_reach_the_handler() {
        let d = dispatcher();
        assert_eq!(d.execute(&Who(0), "give mod:ruby 10 true"), Ok(11));
        assert!(matches!(
            d.execute(&Who(0), "give Bad:Id 1 true"),
            Err(CommandError::BadArgument { .. })
        ));
        assert!(matches!(
            d.execute(&Who(0), "give stone 1 maybe"),
            Err(CommandError::BadArgument { .. })
        ));
    }

    #[test]
    fn args_are_read_back_by_name_and_type() {
        let mut args = Args::default();
        args.0.push(("n".into(), Value::Int(4)));
        args.0.push(("id".into(), Value::Id(id("a:b"))));
        assert_eq!(args.int("n"), Some(4));
        assert_eq!(args.float("n"), None, "the wrong type is not coerced");
        assert_eq!(args.id("id").map(Identifier::as_str), Some("a:b"));
        assert_eq!(args.text("missing"), None);
    }

    #[test]
    fn a_duplicate_root_is_refused() {
        let mut d = dispatcher();
        assert_eq!(
            d.register(literal("heal")),
            Err(CommandError::Duplicate("heal".into()))
        );
        assert!(
            d.register(argument("x", ArgType::Word)).is_err(),
            "a root must be a literal"
        );
    }

    #[test]
    fn usage_lists_only_what_the_source_may_run() {
        let d = dispatcher();
        let low = d.usage(&Who(0));
        assert!(low.contains(&"heal".to_owned()) && low.contains(&"heal <amount>".to_owned()));
        assert!(low.contains(&"mode fast".to_owned()) && low.contains(&"mode <name>".to_owned()));
        assert!(!low.iter().any(|u| u.starts_with("ban")));
        assert!(d.usage(&Who(3)).contains(&"ban <who>".to_owned()));
    }
}
