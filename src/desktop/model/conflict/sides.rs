//! Who is on each side of a conflicted path (design `05`, 2g): the words of
//! the column headers and of Keep theirs, from the author and the time the
//! library gives each side.
//!
//! Without a name for both sides, or when both are one author (one person on
//! two machines), the sheet keeps its plain words: "Yours", "Theirs" and
//! "Keep theirs".

use manyhands::repository::ConflictSideChangeDto;
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

/// The plain words, where no side is named.
pub(crate) const YOURS: &str = "Yours";
pub(crate) const THEIRS: &str = "Theirs";
pub(crate) const KEEP_THEIRS: &str = "Keep theirs";

/// What one side of one path changed: its newest commit's author, as
/// `Name <email>`, and time (RFC 3339, UTC).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SideChange {
    author: String,
    at: String,
}

impl From<&ConflictSideChangeDto> for SideChange {
    fn from(change: &ConflictSideChangeDto) -> Self {
        Self {
            author: change.author.clone(),
            at: change.at.clone(),
        }
    }
}

impl SideChange {
    /// The author's name, without the email; none when it is empty.
    fn name(&self) -> Option<&str> {
        let name = self.author.split(" <").next().unwrap_or_default().trim();
        (!name.is_empty()).then_some(name)
    }

    /// The time of day in the zone `offset` gives, `HH:MM`; as given when it
    /// cannot be read.
    fn clock(&self, offset: impl Fn(i64) -> Option<UtcOffset>) -> String {
        let Ok(at) = OffsetDateTime::parse(&self.at, &Rfc3339) else {
            return self.at.clone();
        };
        let at = at.to_offset(offset(at.unix_timestamp()).unwrap_or(UtcOffset::UTC));
        format!("{:02}:{:02}", at.hour(), at.minute())
    }
}

/// The words that name the two sides of a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SideLabels {
    /// The mine column's header.
    pub yours: String,
    /// The theirs column's header.
    pub theirs: String,
    /// The button that keeps theirs.
    pub keep_theirs: String,
}

impl SideLabels {
    pub(crate) fn plain() -> Self {
        Self {
            yours: YOURS.to_owned(),
            theirs: THEIRS.to_owned(),
            keep_theirs: KEEP_THEIRS.to_owned(),
        }
    }

    /// "Yours · {name} · {time}", "{first name}'s · {name} · {time}" and
    /// "Keep {first name}'s", times in the zone `offset` gives; the plain
    /// words unless both sides are named by different authors.
    pub(crate) fn of(
        yours: Option<&SideChange>,
        theirs: Option<&SideChange>,
        offset: impl Fn(i64) -> Option<UtcOffset> + Copy,
    ) -> Self {
        let (Some(yours), Some(theirs)) = (yours, theirs) else {
            return Self::plain();
        };
        let (Some(mine), Some(other)) = (yours.name(), theirs.name()) else {
            return Self::plain();
        };
        if yours.author == theirs.author {
            return Self::plain();
        }
        let first = other.split_whitespace().next().unwrap_or(other);
        Self {
            yours: format!("{YOURS} \u{b7} {mine} \u{b7} {}", yours.clock(offset)),
            theirs: format!("{first}'s \u{b7} {other} \u{b7} {}", theirs.clock(offset)),
            keep_theirs: format!("Keep {first}'s"),
        }
    }
}
