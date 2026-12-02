//! Backend-neutral basic types shared by every SAPI crate.
//!
//! Nothing here calls a game. These are the words SAPI uses to talk about the game in a way that
//! does not depend on which game it is: which side of the connection something runs on, which
//! backend is in use, and how players are named.

use std::fmt;

/// Which side of the connection code runs on.
///
/// A hook that fires on the client is [`Side::Client`], one that fires on the server (a dedicated
/// server, or the integrated server of a single-player world) is [`Side::Server`], and one the
/// game fires on both is [`Side::Both`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// Runs on the player's own game window.
    Client,
    /// Runs on the server thread.
    Server,
    /// The game fires it on both.
    Both,
}

impl Side {
    /// Whether something that runs on `self` can run where `other` runs.
    ///
    /// [`Side::Both`] overlaps every side; [`Side::Client`] and [`Side::Server`] overlap only themselves.
    #[must_use]
    pub fn overlaps(self, other: Side) -> bool {
        self == Side::Both || other == Side::Both || self == other
    }
}

/// The game a SAPI build was compiled for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Backend {
    /// Starling, at the build named by [`Backend::target`].
    Starling,
    /// Sunrise, at the build named by [`Backend::target`].
    Sunrise,
}

impl Backend {
    /// The game's name as it is written in its own documentation.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Backend::Starling => "Starling",
            Backend::Sunrise => "Sunrise",
        }
    }

    /// The release this SAPI build was checked against.
    ///
    /// Native mods are tied to one exact game build, so a SAPI release states the build it was
    /// checked against rather than a range.
    #[must_use]
    pub fn target(self) -> &'static str {
        match self {
            Backend::Starling => "v0.9.0",
            Backend::Sunrise => "unpinned",
        }
    }
}

impl fmt::Display for Backend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.name(), self.target())
    }
}

/// A player's identity: the 128-bit UUID the game uses, as a number.
///
/// This is the same value both games hand to hooks, so SAPI keeps it as it is instead of
/// wrapping it in a heavier type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlayerId(pub u128);

impl fmt::Display for PlayerId {
    /// Writes the id as a hyphenated lowercase UUID.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.0;
        write!(
            f,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            (v >> 96) as u32,
            (v >> 80) as u16,
            (v >> 64) as u16,
            (v >> 48) as u16,
            (v & 0xffff_ffff_ffff) as u64
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_overlaps_everything() {
        assert!(Side::Both.overlaps(Side::Client));
        assert!(Side::Server.overlaps(Side::Both));
        assert!(Side::Client.overlaps(Side::Client));
        assert!(!Side::Client.overlaps(Side::Server));
    }

    #[test]
    fn player_id_displays_as_a_uuid() {
        let id = PlayerId(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
        assert_eq!(id.to_string(), "01234567-89ab-cdef-0123-456789abcdef");
        assert_eq!(PlayerId(1).to_string(), "00000000-0000-0000-0000-000000000001");
    }

    #[test]
    fn backend_display_names_the_target() {
        assert_eq!(Backend::Starling.to_string(), "Starling v0.9.0");
    }
}
