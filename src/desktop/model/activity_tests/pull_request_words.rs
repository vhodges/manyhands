//! Part F item 4, Activity's request words for a pull-request repository: a
//! close reads "Recording the closure of <item>" and "Recorded the closure
//! of <item>", a promote "Approving <item>" and "Approved <item>", with the
//! `Words.verb` forms "record the closure of <item>" and "approve <item>"
//! and the stage words of the path. A direct repository's words are today's.
//! The withdraw's and the cleanup's words come with their intents (Tasks 9
//! and 11).

use manyhands::repository::ProgressStage;

use super::support::{answer, derive_in, facts, finish, item, queue, root, row_of, stage, start};
use crate::desktop::{
    model::{activity::SharingFacts, operations::Operations},
    services::requests::Intent,
};

#[test]
fn pull_request_request_words() {
    use manyhands::results::{Outcome, ResultCode};
    let close = || Intent::TicketClose {
        root: root(),
        id: item(),
    };
    let promote = || Intent::DocumentPromote {
        root: root(),
        id: item(),
    };
    // Intent, the repository's mode, then what its row says queued, running
    // at a stage, finished and refused.
    #[allow(clippy::type_complexity)]
    let rows: Vec<(&str, Intent, bool, [ProgressStage; 2], [&str; 5])> = vec![
        (
            "a pull-request close",
            close(),
            true,
            [ProgressStage::Recording, ProgressStage::Publishing],
            [
                "Waiting to record the closure of \u{201c}Plan\u{201d}",
                "Recording the closure of \u{201c}Plan\u{201d}\u{2026} \u{b7} Recording the closure\u{2026}",
                "Recording the closure of \u{201c}Plan\u{201d}\u{2026} \u{b7} Sharing the branch\u{2026}",
                "Recorded the closure of \u{201c}Plan\u{201d}",
                "Couldn't record the closure of \u{201c}Plan\u{201d}",
            ],
        ),
        (
            "a pull-request promote",
            promote(),
            true,
            // A pull-request promote reports `connecting` to `pushing` only.
            [ProgressStage::Connecting, ProgressStage::Pushing],
            [
                "Waiting to approve \u{201c}Plan\u{201d}",
                "Approving \u{201c}Plan\u{201d}\u{2026} \u{b7} Connecting\u{2026}",
                "Approving \u{201c}Plan\u{201d}\u{2026} \u{b7} Sending your saved changes\u{2026}",
                "Approved \u{201c}Plan\u{201d}",
                "Couldn't approve \u{201c}Plan\u{201d}",
            ],
        ),
        (
            "a direct close",
            close(),
            false,
            [ProgressStage::Recording, ProgressStage::Publishing],
            [
                "Waiting to close \u{201c}Plan\u{201d}",
                "Closing \u{201c}Plan\u{201d}\u{2026} \u{b7} Marking it closed\u{2026}",
                "Closing \u{201c}Plan\u{201d}\u{2026} \u{b7} Sharing trunk\u{2026}",
                "Closed \u{201c}Plan\u{201d}",
                "Couldn't close \u{201c}Plan\u{201d}",
            ],
        ),
        (
            "a direct promote",
            promote(),
            false,
            [ProgressStage::Recording, ProgressStage::Publishing],
            [
                "Waiting to approve and merge \u{201c}Plan\u{201d}",
                "Approving and merging \u{201c}Plan\u{201d}\u{2026} \u{b7} Marking it closed\u{2026}",
                "Approving and merging \u{201c}Plan\u{201d}\u{2026} \u{b7} Sharing trunk\u{2026}",
                "Approved and merged \u{201c}Plan\u{201d}",
                "Couldn't approve and merge \u{201c}Plan\u{201d}",
            ],
        ),
    ];
    let mut failures = Vec::new();
    for (name, intent, pull_request, stages, want) in rows {
        let sharing = SharingFacts {
            pull_request,
            remote: Some("origin".to_owned()),
        };
        let title = |operations: &Operations| {
            let rows = derive_in(operations, &|_| facts(), true, Some("trunk"), &sharing);
            row_of(&rows, 1).title.clone()
        };
        let mut operations = Operations::default();
        queue(&mut operations, 1, intent.clone());
        let mut found = vec![title(&operations)];
        start(&mut operations, 1);
        stage(&mut operations, 1, stages[0], None);
        found.push(title(&operations));
        stage(&mut operations, 1, stages[1], None);
        found.push(title(&operations));
        finish(&mut operations, 1, answer(Outcome::Success, ResultCode::Ok));
        found.push(title(&operations));
        let mut refused = Operations::default();
        queue(&mut refused, 1, intent);
        start(&mut refused, 1);
        finish(
            &mut refused,
            1,
            answer(Outcome::Error, ResultCode::PushRejected),
        );
        found.push(title(&refused));
        for (found, want) in found.iter().zip(want) {
            if found != want {
                failures.push(format!("{name}: found {found:?}, expected {want:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
