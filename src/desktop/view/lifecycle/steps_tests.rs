//! L3's stages and the steps they light (D5 design, L3; review M-4), with
//! no repository: the remote stages a local-only run never reports, and the
//! stages a run leaves out (R-14, R-15).

use manyhands::repository::ProgressStage;

use super::outcome::{LifecyclePath, StepKey, StepState, lit, running_states, stage_step};

const ALL: [StepKey; 6] = [
    StepKey::Save,
    StepKey::ShareContext,
    StepKey::MarkClosed,
    StepKey::Merge,
    StepKey::SharePrimary,
    StepKey::TidyUp,
];

fn words(states: Vec<StepState>) -> Vec<&'static str> {
    states.into_iter().map(StepState::words).collect()
}

#[test]
fn each_stage_lights_its_step() {
    use ProgressStage::*;
    for stage in [Connecting, Fetching, UpdatingLocal, Pushing] {
        assert!(
            stage_step(LifecyclePath::Direct, stage) == Some(StepKey::ShareContext),
            "{stage:?}"
        );
    }
    assert!(stage_step(LifecyclePath::Direct, Recording) == Some(StepKey::MarkClosed));
    assert!(stage_step(LifecyclePath::Direct, Integrating) == Some(StepKey::Merge));
    assert!(stage_step(LifecyclePath::Direct, Publishing) == Some(StepKey::SharePrimary));
    assert!(stage_step(LifecyclePath::Direct, CleaningUp) == Some(StepKey::TidyUp));
    for stage in [Accepted, Observing, Writing, Verifying, Indexing, Stopping] {
        assert!(
            stage_step(LifecyclePath::Direct, stage).is_none(),
            "{stage:?}"
        );
    }
}

#[test]
fn a_remote_run_shares_its_copy_then_main() {
    let at = |stage| {
        words(running_states(
            &ALL,
            stage_step(LifecyclePath::Direct, stage),
        ))
    };
    assert_eq!(
        at(ProgressStage::Fetching),
        [
            "Done",
            "Running",
            "Not started",
            "Not started",
            "Not started",
            "Not started"
        ]
    );
    assert_eq!(
        at(ProgressStage::Publishing),
        ["Done", "Done", "Done", "Done", "Running", "Not started"]
    );
    assert_eq!(
        words(running_states(&ALL, None)),
        [
            "Done",
            "Not started",
            "Not started",
            "Not started",
            "Not started",
            "Not started"
        ],
        "before any step, only the save is done"
    );
}

/// R-14: an already-contained merge reports no `integrating`; it is done
/// once a later stage comes.
#[test]
fn an_already_contained_merge_is_done_once_a_later_stage_comes() {
    let states = words(running_states(
        &ALL,
        stage_step(LifecyclePath::Direct, ProgressStage::CleaningUp),
    ));
    assert_eq!(states[3], "Done");
    assert_eq!(states[5], "Running");
}

/// R-15: a closure already recorded reports no `recording`; Mark as closed
/// is done once `integrating` comes.
#[test]
fn an_existing_closure_is_marked_once_integrating_comes() {
    let states = words(running_states(
        &ALL,
        stage_step(LifecyclePath::Direct, ProgressStage::Integrating),
    ));
    assert_eq!(states[2], "Done");
    assert_eq!(states[3], "Running");
}

// Task 7: the pull-request paths' steps (design Part F items 2 and 3; Table
// F3). Each is read as model state: keys, titles, which step is lit and
// which is done, never how they are drawn.

use manyhands::{
    repository::{
        ItemDtoKind, LifecyclePlannedClosureDto, LifecycleRecording, MutationDataDto,
        PullRequestClosureAction, PullRequestClosurePreviewDto, PullRequestClosurePreviewType,
        PullRequestDto, PullRequestPromotionPreviewDto, PullRequestPromotionPreviewType,
        PullRequestPromotionSituation,
    },
    results::{CheckpointEffect, Effects, Envelope, Outcome, PublicationEffect, ResultCode, Scope},
};
use serde_json::json;

use super::{
    Plan,
    confirm::Step,
    outcome::{Ending, Reach, steps_by_kind},
};

const ITEM: &str = "01ARZ3NDEKTSV4RRFFQ69G5KC0";

fn name_of(key: StepKey) -> &'static str {
    match key {
        StepKey::Save => "Save",
        StepKey::ShareContext => "ShareContext",
        StepKey::RecordClosure => "RecordClosure",
        StepKey::ShareBranch => "ShareBranch",
        StepKey::MarkClosed => "MarkClosed",
        StepKey::Merge => "Merge",
        StepKey::SharePrimary => "SharePrimary",
        StepKey::TidyUp => "TidyUp",
    }
}

fn key_named(name: &str) -> StepKey {
    [
        StepKey::Save,
        StepKey::ShareContext,
        StepKey::RecordClosure,
        StepKey::ShareBranch,
        StepKey::MarkClosed,
        StepKey::Merge,
        StepKey::SharePrimary,
        StepKey::TidyUp,
    ]
    .into_iter()
    .find(|key| name_of(*key) == name)
    .unwrap_or_else(|| panic!("no step {name}"))
}

fn shown(steps: &[Step]) -> Vec<(&'static str, String)> {
    steps
        .iter()
        .map(|step| (name_of(step.key), step.title.clone()))
        .collect()
}

fn expected(steps: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    steps
        .iter()
        .map(|(key, title)| (*key, (*title).to_owned()))
        .collect()
}

/// Records `name` as failed when `found` is not `want`: a table judges
/// every row, so that one run names every row that is wrong.
fn judge<T: PartialEq + std::fmt::Debug>(
    failures: &mut Vec<String>,
    name: &str,
    found: T,
    want: T,
) {
    if found != want {
        failures.push(format!("{name}: found {found:?}, expected {want:?}"));
    }
}

fn link() -> PullRequestDto {
    PullRequestDto {
        source: "manyhands/ticket/a".to_owned(),
        target: "main".to_owned(),
        forge: None,
        url: None,
    }
}

fn close_plan(action: PullRequestClosureAction) -> Plan {
    Plan::PullRequestClose(Box::new(PullRequestClosurePreviewDto {
        r#type: PullRequestClosurePreviewType::PullRequestClosurePreview,
        root: "/fixture/a".to_owned(),
        action,
        item_id: ITEM.to_owned(),
        slug: None,
        branch: "manyhands/ticket/a".to_owned(),
        primary_branch: "main".to_owned(),
        remote: Some("origin".to_owned()),
        context_oid: None,
        tracking_primary_oid: None,
        closure: LifecyclePlannedClosureDto {
            recording: LifecycleRecording::Record,
            closed_by: "Ada <ada@example.invalid>".to_owned(),
        },
        retired_context: None,
        unheld: Vec::new(),
        pull_request: Some(link()),
    }))
}

fn promote_plan() -> Plan {
    Plan::PullRequestPromote(Box::new(PullRequestPromotionPreviewDto {
        r#type: PullRequestPromotionPreviewType::PullRequestPromotionPreview,
        item_id: ITEM.to_owned(),
        path: "docs/plan.md".to_owned(),
        branch: "manyhands/document/a".to_owned(),
        primary_branch: "main".to_owned(),
        remote: Some("origin".to_owned()),
        context_oid: "0123456789012345678901234567890123456789".to_owned(),
        remote_context_oid: None,
        situation: PullRequestPromotionSituation::First,
        pull_request: link(),
    }))
}

/// A branch record's answer: its closure's `recording` and `publication`.
fn closure_data(action: &str, recording: &str, publication: Option<&str>) -> MutationDataDto {
    MutationDataDto::PullRequestClosure(Box::new(
        manyhands::repository::PullRequestClosureMutationDto::from_stored_for_testing(&json!({
            "type": "pull_request_closure",
            "action": action,
            "closure": {"recording": recording, "closed_at": null},
            "checkpoint_oid": null,
            "publication": publication,
            "retired_context": null,
            "pull_request": null,
            "blockers": [],
        }))
        .expect("a pull-request closure's data"),
    ))
}

fn promotion_data(publication: Option<&str>) -> MutationDataDto {
    MutationDataDto::PullRequestPromotion(Box::new(
        manyhands::repository::PullRequestPromotionMutationDto::from_stored_for_testing(&json!({
            "type": "pull_request_promotion",
            "item_id": ITEM,
            "publication": publication,
            "primary_holds": false,
            "pull_request": null,
            "blockers": [],
        }))
        .expect("a pull-request promotion's data"),
    ))
}

/// What a run answered `code` with `data` and `effects` reports.
fn answered(
    code: ResultCode,
    data: Option<MutationDataDto>,
    effects: Effects,
) -> Envelope<MutationDataDto> {
    let mut envelope = Envelope::<MutationDataDto>::mutation(
        "ticket close",
        Scope::default(),
        Outcome::Partial,
        code,
    );
    envelope.data = data;
    envelope.effects = effects;
    envelope
}

/// What each stage a path reports lights, one row per path and run. The
/// stages are Baseline Fact 24's, as the execution ledger's Appendix C
/// section 3 re-reads them from the library (a first run, a closure the
/// branch holds already, a promote).
#[test]
fn pull_request_steps_light_in_order() {
    use ProgressStage::{
        Connecting, Fetching, Observing, Publishing, Pushing, Recording, UpdatingLocal,
    };
    const CLOSE_STEPS: [(&str, &str); 4] = [
        ("Save", "Save your latest edits"),
        ("ShareContext", "Bring in main and share with origin"),
        ("RecordClosure", "Record the closure"),
        ("ShareBranch", "Share the branch with origin"),
    ];
    const NEW_BRANCH_STEPS: [(&str, &str); 2] = [
        (
            "RecordClosure",
            "Record the closure on a new branch from main",
        ),
        ("ShareBranch", "Share the branch with origin"),
    ];
    // F7-33, Table F3: a withdraw has no Save step, and brings in the primary
    // before it withdraws.
    const WITHDRAW_STEPS: [(&str, &str); 2] = [
        ("ShareContext", "Bring in main and share with origin"),
        ("ShareBranch", "Withdraw the closure and share the branch"),
    ];
    const PROMOTE_STEPS: [(&str, &str); 2] = [
        ("Save", "Save your latest edits"),
        (
            "ShareContext",
            "Bring in main and share the branch with origin",
        ),
    ];
    // Path, the plan, the item's kind, its steps, and each run: its stages
    // and the marks after each.
    #[allow(clippy::type_complexity)]
    let rows: Vec<(
        &str,
        LifecyclePath,
        Plan,
        ItemDtoKind,
        &[(&str, &str)],
        Vec<(&str, Vec<(ProgressStage, Vec<&str>)>)>,
    )> = vec![
        (
            "a pull-request close",
            LifecyclePath::PullRequestClose,
            close_plan(PullRequestClosureAction::Close),
            ItemDtoKind::Ticket,
            &CLOSE_STEPS,
            vec![
                (
                    "a first run",
                    vec![
                        (
                            Observing,
                            vec!["Done", "Not started", "Not started", "Not started"],
                        ),
                        (
                            Connecting,
                            vec!["Done", "Running", "Not started", "Not started"],
                        ),
                        (
                            Fetching,
                            vec!["Done", "Running", "Not started", "Not started"],
                        ),
                        (
                            UpdatingLocal,
                            vec!["Done", "Running", "Not started", "Not started"],
                        ),
                        (
                            Pushing,
                            vec!["Done", "Running", "Not started", "Not started"],
                        ),
                        (Recording, vec!["Done", "Done", "Running", "Not started"]),
                        (Publishing, vec!["Done", "Done", "Done", "Running"]),
                    ],
                ),
                (
                    "the branch holds the closure: no recording",
                    vec![
                        (
                            Connecting,
                            vec!["Done", "Running", "Not started", "Not started"],
                        ),
                        (
                            Pushing,
                            vec!["Done", "Running", "Not started", "Not started"],
                        ),
                        (Publishing, vec!["Done", "Done", "Done", "Running"]),
                    ],
                ),
            ],
        ),
        (
            "a close through a new branch",
            LifecyclePath::NewBranch,
            close_plan(PullRequestClosureAction::NewBranch),
            ItemDtoKind::Ticket,
            &NEW_BRANCH_STEPS,
            vec![
                (
                    "a first run",
                    vec![
                        (Observing, vec!["Not started", "Not started"]),
                        (Recording, vec!["Running", "Not started"]),
                        (Publishing, vec!["Done", "Running"]),
                    ],
                ),
                (
                    "the closure is kept from the old tip: no recording",
                    vec![
                        (Observing, vec!["Not started", "Not started"]),
                        (Publishing, vec!["Done", "Running"]),
                    ],
                ),
            ],
        ),
        (
            "a withdraw",
            LifecyclePath::Withdraw,
            close_plan(PullRequestClosureAction::Withdraw),
            ItemDtoKind::Ticket,
            &WITHDRAW_STEPS,
            vec![
                (
                    "a first run: `recording` is suppressed",
                    vec![
                        (Observing, vec!["Not started", "Not started"]),
                        (Connecting, vec!["Running", "Not started"]),
                        (Fetching, vec!["Running", "Not started"]),
                        (UpdatingLocal, vec!["Running", "Not started"]),
                        (Pushing, vec!["Running", "Not started"]),
                        (Publishing, vec!["Done", "Running"]),
                    ],
                ),
                (
                    "a rerun, retry, resend or resume reports `recording` (Ruling 6a-4): it lights the withdraw's own step",
                    vec![
                        (Connecting, vec!["Running", "Not started"]),
                        (Pushing, vec!["Running", "Not started"]),
                        (Recording, vec!["Done", "Running"]),
                        (Publishing, vec!["Done", "Running"]),
                    ],
                ),
            ],
        ),
        (
            "a pull-request promote",
            LifecyclePath::PullRequestPromote,
            promote_plan(),
            ItemDtoKind::Document,
            &PROMOTE_STEPS,
            vec![(
                "decision 12: connecting to pushing only, and a recording or a publishing lights nothing new",
                vec![
                    (Observing, vec!["Done", "Not started"]),
                    (Connecting, vec!["Done", "Running"]),
                    (Fetching, vec!["Done", "Running"]),
                    (UpdatingLocal, vec!["Done", "Running"]),
                    (Pushing, vec!["Done", "Running"]),
                    (Recording, vec!["Done", "Running"]),
                    (Publishing, vec!["Done", "Running"]),
                ],
            )],
        ),
    ];
    let mut failures = Vec::new();
    for (name, path, plan, kind, steps, runs) in rows {
        // The steps by the plan, and by the path of a run without it.
        let by_plan = plan.steps();
        judge(
            &mut failures,
            &format!("{name}: by its plan"),
            shown(&by_plan),
            expected(steps),
        );
        judge(
            &mut failures,
            &format!("{name}: its plan's path"),
            plan.path(),
            path,
        );
        let by_path = steps_by_kind(path, kind, None, "main", Some(Some("origin")));
        judge(
            &mut failures,
            &format!("{name}: by its path"),
            shown(&by_path),
            expected(steps),
        );
        let keys: Vec<StepKey> = steps.iter().map(|(key, _)| key_named(key)).collect();
        // Each stage lights its step, and what is lit never goes back.
        for (run, stages) in runs {
            let mut reached = None;
            let mut marks = Vec::new();
            for (stage, want) in &stages {
                reached = lit(reached, Some((path, *stage)));
                marks = words(running_states(&keys, reached));
                judge(
                    &mut failures,
                    &format!("{name}, {run}: after {stage:?}"),
                    marks.clone(),
                    want.clone(),
                );
            }
            for replayed in [Connecting, Observing] {
                let before = reached;
                reached = lit(reached, Some((path, replayed)));
                judge(
                    &mut failures,
                    &format!("{name}, {run}: a replayed {replayed:?} lights nothing new"),
                    words(running_states(&keys, reached)),
                    marks.clone(),
                );
                if reached != before {
                    failures.push(format!("{name}, {run}: {replayed:?} moved the lit step"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Each step's done mark, from a canned answer (Table F3's marks), and how
/// far the run reads as having got: no pull-request path reads as merged
/// into the primary or shared (Ruling 0-1), whichever stage lit last.
#[test]
fn pull_request_done_marks_follow_the_answer() {
    use ProgressStage::{Connecting, Publishing, Pushing, Recording};
    let committed = Effects {
        checkpoint: CheckpointEffect::Committed,
        ..Effects::not_requested()
    };
    let shared = Effects {
        publication: PublicationEffect::Published,
        ..committed.clone()
    };
    let close = |recording, publication| Some(closure_data("close", recording, publication));
    let new_branch =
        |recording, publication| Some(closure_data("new_branch", recording, publication));
    let withdraw = |recording, publication| Some(closure_data("withdraw", recording, publication));
    // Name, path, the answer's code, data and effects, the last stage seen,
    // and each step's mark.
    #[allow(clippy::type_complexity)]
    let rows: Vec<(
        &str,
        LifecyclePath,
        ResultCode,
        Option<MutationDataDto>,
        Effects,
        Option<ProgressStage>,
        Vec<&str>,
    )> = vec![
        (
            "a close stopped at the context",
            LifecyclePath::PullRequestClose,
            ResultCode::Cancelled,
            close("none", None),
            Effects::not_requested(),
            Some(Connecting),
            vec!["Done", "Not done", "Not done", "Not done"],
        ),
        (
            "a close recorded, not shared",
            LifecyclePath::PullRequestClose,
            ResultCode::Cancelled,
            close("recorded", None),
            committed.clone(),
            Some(Recording),
            vec!["Done", "Done", "Done", "Not done"],
        ),
        (
            "a close that kept its closure and found the branch shared",
            LifecyclePath::PullRequestClose,
            ResultCode::Cancelled,
            close("existing", Some("current")),
            Effects::not_requested(),
            Some(Publishing),
            vec!["Done", "Done", "Done", "Done"],
        ),
        (
            "a close recorded and shared",
            LifecyclePath::PullRequestClose,
            ResultCode::Cancelled,
            close("recorded", Some("published")),
            shared.clone(),
            Some(Publishing),
            vec!["Done", "Done", "Done", "Done"],
        ),
        (
            "a close that failed sharing, with no answer's data",
            LifecyclePath::PullRequestClose,
            ResultCode::PushRejected,
            None,
            Effects::not_requested(),
            Some(Publishing),
            vec!["Done", "Done", "Done", "Failed"],
        ),
        (
            "a close stopped at pushing, with no answer's data",
            LifecyclePath::PullRequestClose,
            ResultCode::Cancelled,
            None,
            Effects::not_requested(),
            Some(Pushing),
            vec!["Done", "Not done", "Not done", "Not done"],
        ),
        (
            "a new branch that wrote nothing",
            LifecyclePath::NewBranch,
            ResultCode::Cancelled,
            new_branch("none", None),
            Effects::not_requested(),
            None,
            vec!["Not done", "Not done"],
        ),
        (
            "a new branch recorded, not shared",
            LifecyclePath::NewBranch,
            ResultCode::Cancelled,
            new_branch("recorded", None),
            committed.clone(),
            Some(Recording),
            vec!["Done", "Not done"],
        ),
        (
            "a new branch recorded and shared",
            LifecyclePath::NewBranch,
            ResultCode::Cancelled,
            new_branch("recorded", Some("published")),
            shared.clone(),
            Some(Publishing),
            vec!["Done", "Done"],
        ),
        // Table F3's withdraw: ShareContext as a close's, ShareBranch from
        // the publication alone; its commit takes a closure back.
        (
            "a withdraw that wrote nothing",
            LifecyclePath::Withdraw,
            ResultCode::Cancelled,
            withdraw("none", None),
            Effects::not_requested(),
            Some(Connecting),
            vec!["Not done", "Not done"],
        ),
        (
            "a withdraw committed, not shared: the commit is no sharing",
            LifecyclePath::Withdraw,
            ResultCode::Cancelled,
            withdraw("withdrawn", None),
            committed.clone(),
            Some(Recording),
            vec!["Done", "Not done"],
        ),
        (
            "a withdraw committed and shared",
            LifecyclePath::Withdraw,
            ResultCode::Cancelled,
            withdraw("withdrawn", Some("published")),
            shared.clone(),
            Some(Publishing),
            vec!["Done", "Done"],
        ),
        (
            "a withdraw that found the branch shared",
            LifecyclePath::Withdraw,
            ResultCode::Cancelled,
            withdraw("withdrawn", Some("current")),
            Effects::not_requested(),
            Some(Publishing),
            vec!["Done", "Done"],
        ),
        (
            "a promote that shared the branch",
            LifecyclePath::PullRequestPromote,
            ResultCode::Cancelled,
            Some(promotion_data(Some("published"))),
            shared.clone(),
            Some(Pushing),
            vec!["Done", "Done"],
        ),
        (
            "a promote that found it shared",
            LifecyclePath::PullRequestPromote,
            ResultCode::Cancelled,
            Some(promotion_data(Some("current"))),
            Effects::not_requested(),
            Some(Pushing),
            vec!["Done", "Done"],
        ),
        (
            "a promote that committed and did not share: the commit is no sharing",
            LifecyclePath::PullRequestPromote,
            ResultCode::Cancelled,
            Some(promotion_data(None)),
            committed.clone(),
            Some(Pushing),
            vec!["Done", "Not done"],
        ),
    ];
    let mut failures = Vec::new();
    for (name, path, code, data, effects, last, want) in rows {
        let keys: Vec<StepKey> = match path {
            LifecyclePath::PullRequestClose => vec![
                StepKey::Save,
                StepKey::ShareContext,
                StepKey::RecordClosure,
                StepKey::ShareBranch,
            ],
            LifecyclePath::NewBranch => vec![StepKey::RecordClosure, StepKey::ShareBranch],
            LifecyclePath::Withdraw => vec![StepKey::ShareContext, StepKey::ShareBranch],
            _ => vec![StepKey::Save, StepKey::ShareContext],
        };
        let envelope = answered(code, data, effects);
        let reached = last.and_then(|stage| stage_step(path, stage));
        let reach = Reach::of(&envelope, reached);
        let marks = words(reach.states(&keys, Ending::of(&envelope), false));
        judge(&mut failures, &format!("{name}: the marks"), marks, want);
        judge(
            &mut failures,
            &format!("{name}: nothing reached the primary (integrated, shared)"),
            (reach.integrated, reach.shared),
            (false, false),
        );
        // A withdraw's commit is no closure recorded (Table F3).
        if path == LifecyclePath::Withdraw {
            judge(
                &mut failures,
                &format!("{name}: recorded"),
                reach.recorded,
                false,
            );
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// The direct paths keep their steps (exempt: unchanged, Contract 12):
/// today's stages light today's steps, and a run without its preview shows
/// today's list by the item's kind.
#[test]
fn a_direct_close_keeps_its_steps() {
    use ProgressStage::{CleaningUp, Connecting, Integrating, Publishing, Recording};
    let direct = LifecyclePath::Direct;
    for (stage, step) in [
        (Connecting, StepKey::ShareContext),
        (Recording, StepKey::MarkClosed),
        (Integrating, StepKey::Merge),
        (Publishing, StepKey::SharePrimary),
        (CleaningUp, StepKey::TidyUp),
    ] {
        assert!(stage_step(direct, stage) == Some(step), "{stage:?}");
    }
    assert_eq!(
        shown(&steps_by_kind(
            direct,
            ItemDtoKind::Ticket,
            None,
            "main",
            Some(Some("origin"))
        )),
        expected(&[
            ("Save", "Save your latest edits"),
            ("ShareContext", "Share with origin"),
            ("MarkClosed", "Mark as closed"),
            ("Merge", "Merge into main"),
            ("SharePrimary", "Share main with origin"),
            ("TidyUp", "Tidy up"),
        ]),
        "a ticket's close"
    );
    assert_eq!(
        shown(&steps_by_kind(
            direct,
            ItemDtoKind::Document,
            None,
            "main",
            Some(None)
        )),
        expected(&[
            ("Save", "Save your latest edits"),
            ("ShareContext", "Keep on this computer (sharing pending)"),
            ("Merge", "Merge into main"),
            ("TidyUp", "Tidy up"),
        ]),
        "a document's promote, local-only"
    );
}

/// Part F item 4: in a pull-request path `recording` reads "Recording the
/// closure…" (a withdraw's, "Withdrawing the closure…") and `publishing`
/// "Sharing the branch…"; a cleanup's
/// `cleaning_up` reads "Cleaning up…"; every other stage, and every stage of
/// a direct path, reads as before. The dialog's step note, Activity's stage
/// words and `view/operations.rs`'s running label read the one function.
#[test]
fn pull_request_stage_words() {
    use crate::desktop::{
        model::operations::stage_words, services::requests::RequestState,
        view::operations::state_label,
    };
    use ProgressStage::{CleaningUp, Publishing, Recording};
    let overrides = |path: LifecyclePath, stage: ProgressStage| -> Option<&'static str> {
        match (path, stage) {
            (LifecyclePath::Direct, _) => None,
            (LifecyclePath::Cleanup, CleaningUp) => Some("Cleaning up…"),
            (LifecyclePath::Cleanup, _) => None,
            // Task 7's Minor 3: only a rerun, retry, resend or resume reports
            // `recording` on a withdraw, and it says what the step does.
            (LifecyclePath::Withdraw, Recording) => Some("Withdrawing the closure…"),
            (_, Recording) => Some("Recording the closure…"),
            (_, Publishing) => Some("Sharing the branch…"),
            _ => None,
        }
    };
    let mut failures = Vec::new();
    for path in [
        LifecyclePath::Direct,
        LifecyclePath::PullRequestClose,
        LifecyclePath::NewBranch,
        LifecyclePath::PullRequestPromote,
        LifecyclePath::Withdraw,
        LifecyclePath::Cleanup,
    ] {
        for stage in ProgressStage::ALL {
            let direct = stage_words(stage, Some("main"), LifecyclePath::Direct);
            let want = overrides(path, stage).map_or(direct, str::to_owned);
            let found = stage_words(stage, Some("main"), path);
            judge(
                &mut failures,
                &format!("{path:?}, {stage:?}: the step's note"),
                found.clone(),
                want.clone(),
            );
            // The operation area's label says the same, whether the request
            // is accepted or not.
            for accepted in [false, true] {
                let state = RequestState::Running {
                    stage: Some(stage),
                    accepted,
                };
                judge(
                    &mut failures,
                    &format!("{path:?}, {stage:?}: the running label (accepted {accepted})"),
                    state_label(&state, path),
                    format!("Running: {}", stage_words(stage, None, path)),
                );
            }
        }
    }
    // The direct words, pinned as they were.
    for (stage, words) in [
        (Recording, "Marking it closed…"),
        (Publishing, "Sharing main…"),
        (CleaningUp, "Tidying up…"),
    ] {
        judge(
            &mut failures,
            &format!("direct {stage:?}"),
            stage_words(stage, Some("main"), LifecyclePath::Direct),
            words.to_owned(),
        );
    }
    // The label of a pull-request close that is recording.
    judge(
        &mut failures,
        "the label of a pull-request close recording",
        state_label(
            &RequestState::Running {
                stage: Some(Recording),
                accepted: true,
            },
            LifecyclePath::PullRequestClose,
        ),
        "Running: Recording the closure…".to_owned(),
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// Ruling 7-3: a branch record's answer never reads as merged into the
/// primary or shared from the lit step alone, even when a run in a
/// repository not yet listed lit `publishing` through the direct map
/// (`SharePrimary`, past `Merge`): its data says what it did.
#[test]
fn a_branch_answer_is_never_integrated_by_the_lit_step() {
    let answers = [
        (
            "a pull-request close",
            Some(closure_data("close", "recorded", Some("published"))),
        ),
        (
            "a new branch",
            Some(closure_data("new_branch", "recorded", None)),
        ),
        (
            "a pull-request promote",
            Some(promotion_data(Some("published"))),
        ),
        // No data: nothing says it is a branch record, so the lit step reads
        // as it always did.
    ];
    let mut failures = Vec::new();
    for (name, data) in answers {
        let envelope = answered(ResultCode::PushRejected, data, Effects::not_requested());
        for lit in [StepKey::Merge, StepKey::SharePrimary, StepKey::TidyUp] {
            let reach = Reach::of(&envelope, Some(lit));
            judge(
                &mut failures,
                &format!("{name}, lit {}: (integrated, shared)", name_of(lit)),
                (reach.integrated, reach.shared),
                (false, false),
            );
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
