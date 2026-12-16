//! Wave 06 Cycle 06, Part D: a repository whose root is not on the primary
//! (or whose primary has changes) says so on its row, where merges into the
//! primary would go unnoticed. The problem is `Inspected`'s, read from the
//! schedule; every earlier state of Part B outranks the warning, and a
//! first-time setup keeps its row and gains the sentence (R-11, R-40).

use super::*;
use crate::desktop::services::setup_poll::{CheckoutProblem, Inspected};

/// What the row says besides its label, for a primary named `main`.
const SENTENCE: &str =
    "Merges into main aren't noticed until this folder is back on main with no changes.";

/// The scheduler's last read of the repository found `problem`.
pub(super) fn read(s: &mut Scene, problem: CheckoutProblem) {
    s.schedule().inspected = Some(Inspected {
        setup: None,
        checkout: Some(problem),
    });
}

/// A first-time setup in `state`, whose repository has no configuration yet,
/// read with `problem`.
fn first_time(s: &mut Scene, state: &str, problem: CheckoutProblem) {
    s.invalid(ConfigurationState::Missing, Vec::new());
    s.entry.summary.setup = setup("enable", state);
    read(s, problem);
}

struct Row {
    name: &'static str,
    set: Set,
    kind: StateKind,
    label: Option<&'static str>,
    /// The state's sentence, in parts; `None` where the row is not about it.
    sentence: Option<Vec<&'static str>>,
}

fn rows() -> Vec<Row> {
    use CheckoutProblem::{Dirty, NotOnPrimary};
    use StateKind::*;
    // A row that holds today: the warning is only added behind it.
    let earlier = |name, set, kind, label| Row {
        name,
        set,
        kind,
        label,
        sentence: None,
    };
    vec![
        Row {
            name: "not on the primary: the state, label and sentence",
            set: |s| {
                s.checked(Vec::new(), Vec::new());
                read(s, NotOnPrimary);
            },
            kind: OffPrimary,
            label: Some("Not on main"),
            sentence: Some(vec![SENTENCE]),
        },
        Row {
            name: "the primary has changes: the state, label and sentence",
            set: |s| {
                s.checked(Vec::new(), Vec::new());
                read(s, Dirty);
            },
            kind: OffPrimary,
            label: Some("main has changes"),
            sentence: Some(vec![SENTENCE]),
        },
        Row {
            name: "no problem: today's state",
            set: |s| {
                s.checked(Vec::new(), Vec::new());
                s.schedule().inspected = Some(Inspected {
                    setup: None,
                    checkout: None,
                });
            },
            kind: UpToDate,
            label: Some(UP_TO_DATE),
            sentence: None,
        },
        earlier(
            "can't open wins",
            |s| {
                s.unavailable();
                read(s, NotOnPrimary);
            },
            CantOpen,
            Some(CANT_OPEN),
        ),
        earlier(
            "needs fixing wins",
            |s| {
                s.invalid(ConfigurationState::Invalid, Vec::new());
                read(s, NotOnPrimary);
            },
            NeedsFixing,
            Some(NEEDS_FIXING),
        ),
        earlier(
            "checking wins",
            |s| {
                s.checking_now = true;
                read(s, Dirty);
            },
            Checking,
            Some(CHECKING),
        ),
        earlier(
            "locked wins",
            |s| {
                s.schedule().phase = attention(Reason::KeyLocked(key()));
                read(s, Dirty);
            },
            Locked,
            Some(LOCKED),
        ),
        earlier(
            "needs attention wins",
            |s| {
                s.schedule().conflict_pending = true;
                read(s, NotOnPrimary);
            },
            NeedsAttention,
            Some(NEEDS_ATTENTION),
        ),
        Row {
            name: "a published first-time setup keeps its state and gains the sentence",
            set: |s| first_time(s, "published", NotOnPrimary),
            kind: SetupPending,
            label: Some(SETUP_WAITING),
            sentence: Some(vec![SETUP_WAITING_SENTENCE, SENTENCE]),
        },
        Row {
            name: "a published first-time setup, the primary with changes: the same sentence",
            set: |s| first_time(s, "published", Dirty),
            kind: SetupPending,
            label: Some(SETUP_WAITING),
            sentence: Some(vec![SETUP_WAITING_SENTENCE, SENTENCE]),
        },
        Row {
            name: "an unpublished first-time setup has nothing to activate: no sentence",
            set: |s| first_time(s, "recorded", NotOnPrimary),
            kind: SetupPending,
            label: Some(SETUP_NOT_PUBLISHED),
            sentence: Some(vec![SETUP_NOT_PUBLISHED_SENTENCE]),
        },
    ]
}

/// Part D, one table: `Inspected.checkout` gives the row's state, label and
/// sentence; none gives today's state; each earlier state of Part B wins; a
/// published first-time setup keeps its state and gains the sentence.
#[test]
fn the_row_warns_when_the_root_is_off_the_primary() {
    for row in rows() {
        let mut scene = Scene::new();
        (row.set)(&mut scene);
        let state = scene.state();
        assert_eq!(state.kind, row.kind, "{}: kind", row.name);
        assert_eq!(state.label.as_deref(), row.label, "{}: label", row.name);
        if let Some(sentence) = row.sentence {
            assert_eq!(state.sentence, sentence, "{}: sentence", row.name);
        }
    }
}
