use super::*;
use crate::render::test_support::{no_raw_control, stderr, stdout};
use manyhands::results::{Effects, Outcome, ResultCode, Scope, WriteEffect};
use std::collections::HashSet;

#[test]
fn ordering_fields_sorts_nested_objects_without_reordering_arrays() {
    let dto = serde_json::json!({
        "z_last": null,
        "nested": {"z_value": "last\n", "a_value": "first"},
        "entries": [
            {"z_value": "second", "a_value": 2},
            {"z_value": "first", "a_value": 1}
        ],
        "empty": [],
        "a_first": true
    });
    assert_eq!(
        fields(&dto),
        concat!(
            "A first: true\n",
            "Empty: none\n",
            "Entries a value: 2\n",
            "Entries z value: second\n",
            "Entries a value: 1\n",
            "Entries z value: first\n",
            "Nested a value: first\n",
            "Nested z value: last\\n\n",
            "Z last: none\n"
        )
    );
}

#[test]
fn ordering_preview_keeps_effect_sequence_after_sorted_fields() {
    let mut dto = sample(PreviewDetailsDto::Repository(RepositoryPreviewDto {
        root: "root\n".into(),
        primary_branch: "main".into(),
        identity: Some(PreviewIdentityDto {
            name: "Person".into(),
            email: "person@example.invalid".into(),
            source: PreviewIdentitySource::Supplied,
            written_locally: true,
        }),
        slug_prefix: None,
        publication: None,
    }));
    dto.effects = vec![
        PreviewEffectDto {
            effect: PreviewEffect::ConfigurationWritten,
        },
        PreviewEffectDto {
            effect: PreviewEffect::DirectoryCreated,
        },
    ];
    assert_eq!(
        preview(&dto),
        concat!(
            "Preview of command\\r\n",
            "Identity email: person@example.invalid\n",
            "Identity name: Person\n",
            "Identity source: supplied\n",
            "Identity written locally: true\n",
            "Primary branch: main\n",
            "Root: root\\n\n",
            "Slug prefix: none\n",
            "Will write the Manyhands configuration.\n",
            "Will create the directory.\n",
            "Confirmation: confirmation\\n (expires expiry\\t)\n"
        )
    );
}

#[test]
fn a_preview_names_publication_only_when_it_sets_it() {
    let repository = |publication| RepositoryPreviewDto {
        root: "root".into(),
        primary_branch: "main".into(),
        identity: Some(PreviewIdentityDto {
            name: "Person".into(),
            email: "person@example.invalid".into(),
            source: PreviewIdentitySource::Supplied,
            written_locally: false,
        }),
        slug_prefix: None,
        publication,
    };

    let off = repository_fields(&repository(Some(manyhands::repository::Publication::Off)));
    let ordinary = repository_fields(&repository(None));

    assert!(
        off.contains("Primary branch: main\nPublication: off\nRoot: root\n"),
        "{off}"
    );
    assert!(!ordinary.contains("Publication"), "{ordinary}");

    let mut registration = repository(None);
    registration.identity = None;
    let registration = repository_fields(&registration);
    assert!(
        !registration.to_lowercase().contains("identity"),
        "{registration}"
    );
}

#[test]
fn ordering_observation_input_is_stable_for_approve_and_replace() {
    for (pin, expected) in [
        (
            None,
            "Input for host approve:\n{\"algorithm\":\"ssh-ed25519\",\"authority\":\"[2001:db8::1]:2222\",\"fingerprint\":\"SHA256:presented\"}\n",
        ),
        (
            Some("SHA256:old"),
            "Input for host replace:\n{\"algorithm\":\"ssh-ed25519\",\"authority\":\"[2001:db8::1]:2222\",\"fingerprint\":\"SHA256:presented\",\"old_fingerprint\":\"SHA256:old\"}\n",
        ),
    ] {
        let dto = HostObservationDto {
            host: "2001:db8::1".into(),
            port: 2222,
            fetch: true,
            push: false,
            presented_algorithm: "ssh-ed25519".into(),
            presented_fingerprint: "SHA256:presented".into(),
            pinned_algorithm: pin.map(|_| "ssh-ed25519".into()),
            pinned_fingerprint: pin.map(str::to_owned),
            reapproval_required: false,
        };
        let out = observation(&dto);
        assert_eq!(
            &out.stdout[out.stdout.find("Input for host ").unwrap()..],
            expected
        );
        assert!(out.notes.is_empty());
    }
}

#[test]
fn every_preview_effect_has_a_distinct_phrase() {
    let phrases: HashSet<_> = PreviewEffect::ALL
        .iter()
        .map(|e| effect_phrase(*e))
        .collect();
    assert_eq!(phrases.len(), PreviewEffect::ALL.len());
    assert!(phrases.iter().all(|s| !s.is_empty() && !s.contains('_')));
}
fn sample(details: PreviewDetailsDto) -> PreviewDto {
    PreviewDto {
        confirmation_id: "confirmation\n".into(),
        expires_at: "expiry\t".into(),
        command: "command\r".into(),
        scope: Scope::default(),
        effects: vec![PreviewEffectDto {
            effect: PreviewEffect::IdentityWritten,
        }],
        details,
    }
}
#[test]
fn every_details_shape_renders_its_fields() {
    let identity = IdentityDto {
        name: Some("effective-name".into()),
        email: Some("effective-email".into()),
        source: IdentitySource::Repository,
        initials: None,
        initials_source: InitialsSource::None,
    };
    let mut cases = vec![
        PreviewDetailsDto::Repository(RepositoryPreviewDto {
            root: "root\n".into(),
            primary_branch: "branch".into(),
            identity: Some(PreviewIdentityDto {
                name: "name".into(),
                email: "email".into(),
                source: PreviewIdentitySource::Supplied,
                written_locally: true,
            }),
            slug_prefix: Some("prefix".into()),
            publication: None,
        }),
        PreviewDetailsDto::RemoteRemoval(RemoteRemovalPreviewDto {
            root: "root".into(),
            name: "origin".into(),
            fetch_location: Some("fetch".into()),
            push_location: Some("push".into()),
            publication_affected: false,
            polling_affected: true,
        }),
        PreviewDetailsDto::RepositoryRemoval(RepositoryRemovalPreviewDto {
            root: "root".into(),
            enabled_at: Some("time".into()),
            files_changed: false,
            git_state_changed: false,
        }),
        PreviewDetailsDto::KeyDeletion(KeyDeletionPreviewDto {
            id: "key".into(),
            label: "label".into(),
            fingerprint: Some("fingerprint".into()),
            private_key_path: "private-path".into(),
            public_key_path: Some("public-path".into()),
        }),
        PreviewDetailsDto::OperationAbandon(OperationAbandonPreviewDto {
            retirement: None,
            root: "root".into(),
            operation_id: "operation".into(),
            action: None,
            state: "state".into(),
            step: Some("step".into()),
            item_id: Some("item".into()),
            worktree: Some("worktree".into()),
            paths: vec!["path1".into(), "path2".into()],
            paths_complete: true,
            committed: true,
            request_id: Some("request".into()),
            files_changed: false,
            git_state_changed: false,
            evidence: None,
        }),
        PreviewDetailsDto::Identity(IdentityPreviewDto {
            root: "root".into(),
            name: "name".into(),
            email: "email".into(),
            initials: Some("initials".into()),
            current: LocalIdentityDto {
                name: Some("oldname".into()),
                email: Some("oldemail".into()),
                initials: Some("oldinitials".into()),
            },
            effective: identity,
        }),
        PreviewDetailsDto::Host(HostPreviewDto {
            root: "root".into(),
            host: "host".into(),
            port: 2222,
            fetch: true,
            push: false,
            algorithm: "algorithm".into(),
            fingerprint: "fingerprint".into(),
            pinned_algorithm: Some("pinned-algorithm".into()),
            pinned_fingerprint: Some("pinned-fingerprint".into()),
            reapproval_required: true,
        }),
        PreviewDetailsDto::Repair(RepairPreviewDto {
            root: "root".into(),
            path: "path".into(),
            id: "id".into(),
            adoption: true,
            primary_changed: false,
        }),
    ];
    let mut retirement = match &cases[4] {
        PreviewDetailsDto::OperationAbandon(details) => details.clone(),
        _ => unreachable!(),
    };
    retirement.retirement = Some(manyhands::repository::RetirementAbandonMetadata {
        request_id: Some("retained-request\n".into()),
        phase: "branch_deleting".into(),
        owner_epoch: 7,
        index_owner_epoch: 3,
        worktree_removal: manyhands::repository::RetirementRemoval::Observed,
        branch_removal: manyhands::repository::RetirementRemoval::Possible,
        worktree_retained: false,
        branch_retained: true,
        index_pending: true,
    });
    cases.push(PreviewDetailsDto::OperationAbandon(retirement));
    // The abandon of a synchronization: the remote journal's evidence of
    // the push it left, which the person decides the hand-over with. Every
    // field of it is shown.
    let mut synchronization = match &cases[4] {
        PreviewDetailsDto::OperationAbandon(details) => details.clone(),
        _ => unreachable!(),
    };
    synchronization.evidence = Some(manyhands::repository::OperationAbandonEvidenceDto {
        remote_ref_present: Some(true),
        local_oid: Some("local-oid".into()),
        remote_oid: Some("remote-oid".into()),
        push_oid: Some("push-oid".into()),
        push_returned: true,
    });
    cases.push(PreviewDetailsDto::OperationAbandon(synchronization));
    fn leaves(v: &serde_json::Value, out: &str) {
        match v {
            serde_json::Value::Object(m) => {
                for (key, value) in m {
                    // E-10 adds nullable JSON metadata, not a new human line on
                    // every pre-existing ordinary abandon preview: a retirement's,
                    // and a synchronization's push evidence, which an operation of
                    // the local journal has no part in. The abandon of a
                    // synchronization, which has evidence, shows all of it. A
                    // repository preview's null `publication` is JSON only:
                    // the human preview prints it only when it is off
                    // (decision 12).
                    if matches!(key.as_str(), "retirement" | "evidence" | "publication")
                        && value.is_null()
                    {
                        assert!(!out.to_lowercase().contains(key.as_str()), "{out}");
                        continue;
                    }
                    assert!(
                        out.to_lowercase().contains(&key.replace('_', " ")),
                        "missing field {key}: {out}"
                    );
                    leaves(value, out);
                }
            }
            serde_json::Value::Array(a) => {
                for value in a {
                    leaves(value, out)
                }
            }
            serde_json::Value::String(s) => assert!(
                out.contains(&crate::render::field(s)),
                "missing value: {out}"
            ),
            serde_json::Value::Bool(b) => assert!(out.contains(&b.to_string())),
            serde_json::Value::Number(n) => assert!(out.contains(&n.to_string())),
            serde_json::Value::Null => {}
        }
    }
    for details in cases {
        let p = sample(details);
        let out = preview(&p);
        leaves(&serde_json::to_value(&p.details).unwrap(), &out);
        assert!(out.starts_with("Preview of command\\r\n"));
        assert!(out.contains("Confirmation: confirmation\\n (expires expiry\\t)"));
        assert!(out.contains(effect_phrase(PreviewEffect::IdentityWritten)));
        assert!(!out.contains("Apply with"));
    }
}
/// A pull-request close's preview prints its fields, the closure with its
/// `closed_by`, and for a new branch each path the old context holds that the
/// primary does not on a line of its own, as `not on <primary>: <change>
/// <path>`, through the field escaping.
#[test]
fn a_pull_request_closure_preview_prints_its_unheld_paths() {
    let details = PullRequestClosurePreviewDto {
        r#type: PullRequestClosurePreviewType::PullRequestClosurePreview,
        root: "root".into(),
        action: PullRequestClosureAction::NewBranch,
        item_id: "item".into(),
        slug: Some("mh-1".into()),
        branch: "manyhands/ticket/item".into(),
        primary_branch: "main".into(),
        remote: Some("origin".into()),
        context_oid: Some("old-tip".into()),
        tracking_primary_oid: Some("primary-tip".into()),
        closure: LifecyclePlannedClosureDto {
            recording: LifecycleRecording::Record,
            closed_by: "A <a@example.invalid>".into(),
        },
        retired_context: Some("old-tip".into()),
        unheld: vec![
            LifecyclePathChangeDto {
                path: "docs/notes.md".into(),
                change: LifecyclePathChangeKind::Added,
            },
            LifecyclePathChangeDto {
                path: "odd\u{1b}[31m\n.md".into(),
                change: LifecyclePathChangeKind::Deleted,
            },
        ],
        pull_request: None,
    };
    let out = preview(&sample(PreviewDetailsDto::PullRequestClosure(Box::new(
        details,
    ))));
    for line in [
        "Action: new_branch\n",
        "Closure closed by: A <a@example.invalid>\n",
        "Closure recording: record\n",
        "Retired context: old-tip\n",
        "not on main: added docs/notes.md\n",
        "not on main: deleted odd\\u{1b}[31m\\n.md\n",
    ] {
        assert!(out.contains(line), "{line:?} in {out}");
    }
    // No unheld path is listed twice, or left as a field of its own.
    assert!(!out.contains("Unheld"), "{out}");
    no_raw_control(&out);
}
#[test]
fn a_failure_adds_request_operation_effects_and_data_lines() {
    let mut effects = Effects::not_requested();
    effects.write = WriteEffect::Written;
    effects.commit_oid = Some("commit\n".into());
    let e = Envelope::mutation(
        "host approve",
        Scope::default(),
        Outcome::Partial,
        ResultCode::HostMismatch,
    )
    .with_request_id("request\n")
    .with_operation_id("operation\t")
    .with_effects(effects)
    .with_data(MutationDataDto::Host(HostMutationDto {
        host: "host\r".into(),
        port: 22,
        algorithm: "algorithm".into(),
        fingerprint: "requested".into(),
        presented_algorithm: Some("presented-algorithm".into()),
        presented_fingerprint: Some("presented-fingerprint".into()),
    }));
    let out = failure_extra(&e, false);
    for expected in [
        "request: request\\n",
        "operation: operation\\t",
        "effects:",
        "written",
        "commit\\n",
        "host\\r",
        "presented-algorithm",
        "presented-fingerprint",
        "requested",
    ] {
        assert!(out.contains(expected), "{out}");
    }
}
#[test]
fn a_setup_answer_says_how_far_the_setup_has_come_and_where_its_pull_request_opens() {
    let setup = |state: &str, url: Option<&str>| {
        Envelope::mutation(
            "repo enable",
            Scope::default(),
            Outcome::Partial,
            ResultCode::NoSelectedKey,
        )
        .with_data(MutationDataDto::Setup(Box::new(
            manyhands::repository::SetupMutationDto::from_stored_for_testing(&serde_json::json!({
                "type": "setup", "id": "01ARZ3NDEKTSV4RRFFQ69G5FAV", "kind": "enable",
                "state": state, "request_id": "01ARZ3NDEKTSV4RRFFQ69G5FAW",
                "branch": "manyhands/setup/01ARZ3NDEKTSV4RRFFQ69G5FAV", "remote": "origin",
                "integration": "pull_request",
                "pull_request": {"source": "manyhands/setup/01ARZ3NDEKTSV4RRFFQ69G5FAV",
                    "target": "main", "forge": null, "url": url},
            }))
            .unwrap(),
        )))
    };
    let recorded = failure_extra(&setup("recorded", None), false);
    assert!(
        recorded.contains("Setup: recorded, not published yet\n"),
        "{recorded}"
    );
    assert!(
        recorded.contains(
            "open a pull request from manyhands/setup/01ARZ3NDEKTSV4RRFFQ69G5FAV into main"
        ),
        "{recorded}"
    );
    let published = mutation_success(&setup(
        "published",
        Some("https://forge.example.invalid/pr"),
    ))
    .stdout;
    assert!(
        published.contains(
            "Setup: waiting for manyhands/setup/01ARZ3NDEKTSV4RRFFQ69G5FAV to merge into main\n"
        ),
        "{published}"
    );
    assert!(
        published.contains("pull request: https://forge.example.invalid/pr"),
        "{published}"
    );
}
#[test]
fn a_setup_cancel_says_what_it_left_and_hints_a_poll_only_for_a_merged_setup() {
    let cancelled = |remote: &str, local: &str| {
        Envelope::mutation(
            "repo setup-cancel",
            Scope::default(),
            Outcome::Success,
            ResultCode::Ok,
        )
        .with_data(MutationDataDto::SetupCancel(Box::new(
            manyhands::repository::SetupCancelDto::from_stored_for_testing(&serde_json::json!({
                "type": "setup_cancel", "setup_id": "01ARZ3NDEKTSV4RRFFQ69G5FAV",
                "kind": "change", "remote_branch": remote, "local_branch": local,
                "unregistered": false,
            }))
            .unwrap(),
        )))
    };
    // Each branch that was left is said, and both are, when both were.
    let both = mutation_success(&cancelled("kept", "kept")).stdout;
    assert!(
        both.contains("on the remote is at another commit"),
        "{both}"
    );
    assert!(both.contains("The local setup branch was left"), "{both}");
    let remote = mutation_success(&cancelled("kept", "deleted")).stdout;
    assert!(
        remote.contains("on the remote is at another commit"),
        "{remote}"
    );
    assert!(!remote.contains("local setup branch"), "{remote}");
    let local = mutation_success(&cancelled("deleted", "kept")).stdout;
    assert!(local.contains("The local setup branch was left"), "{local}");
    assert!(!local.contains("on the remote"), "{local}");
    assert!(
        !mutation_success(&cancelled("deleted", "deleted"))
            .stdout
            .contains("left")
    );

    // The poll hint is for a setup that has merged, which names its setup in
    // the refusal's data, and for no other `recovery_required`.
    let refusal = || {
        Envelope::mutation(
            "repo setup-cancel",
            Scope::default(),
            Outcome::Blocked,
            ResultCode::RecoveryRequired,
        )
    };
    let merged = failure_extra(
        &refusal().with_data(MutationDataDto::Setup(Box::new(
            manyhands::repository::SetupMutationDto::from_stored_for_testing(&serde_json::json!({
                "type": "setup", "id": "01ARZ3NDEKTSV4RRFFQ69G5FAV", "kind": "enable",
                "state": "published", "request_id": "01ARZ3NDEKTSV4RRFFQ69G5FAW",
                "branch": "manyhands/setup/01ARZ3NDEKTSV4RRFFQ69G5FAV", "remote": "origin",
                "integration": "pull_request",
                "pull_request": {"source": "manyhands/setup/01ARZ3NDEKTSV4RRFFQ69G5FAV",
                    "target": "main", "forge": null, "url": null},
            }))
            .unwrap(),
        ))),
        false,
    );
    assert!(merged.contains("manyhands-cli poll once"), "{merged}");
    assert!(!merged.contains("waiting for"), "{merged}");
    let other = failure_extra(&refusal(), false);
    assert!(!other.contains("poll once"), "{other}");
    // Another command's recovery_required never gets it.
    let mut elsewhere = refusal();
    elsewhere.command = "repo remove".into();
    assert!(!failure_extra(&elsewhere, false).contains("poll once"));
}
#[test]
fn the_wrong_passphrase_hint_appears_only_after_supplied_and_transport_unavailable() {
    for code in [
        ResultCode::TransportUnavailable,
        ResultCode::UnlockFailed,
        ResultCode::Busy,
    ] {
        for supplied in [false, true] {
            let e = Envelope::failure("host approve", Scope::default(), code, vec![]);
            assert_eq!(
                failure_extra(&e, supplied)
                    .contains("hint: if the passphrase was wrong, run the command again\n"),
                supplied && code == ResultCode::TransportUnavailable
            );
        }
    }
}
/// A `busy` held back by a lock, not a row, says which lock in its human
/// output, and a degraded index is not retried by the command line, which
/// would only ask the same degraded index three times.
#[test]
fn a_busy_held_back_by_a_lock_says_which_lock_and_a_degraded_index_is_not_retried() {
    use manyhands::repository::{BusyDto, BusyReason, MutationDataDto, RequestId};
    use manyhands::results::{RecoveryAction, RecoveryActionKind};
    let request = RequestId::parse("01ARZ3NDEKTSV4RRFFQ69G5FX1").unwrap();
    for (reason, hint, retried) in [
        (
            BusyReason::RepositoryLease,
            "hint: another call holds the repository's lease and has no operation to show\n",
            true,
        ),
        (
            BusyReason::IndexLock,
            "hint: another call holds the index's lock and has no operation to show\n",
            true,
        ),
        (
            BusyReason::IndexUnavailable,
            "hint: the index is degraded and must be rebuilt\n",
            false,
        ),
    ] {
        let mut busy = Envelope::failure(
            "ticket save",
            Scope::default(),
            ResultCode::Busy,
            vec![RecoveryAction::new(
                RecoveryActionKind::RequestRetry,
                [("request_id", request.to_string().into())],
            )],
        );
        // With nothing of the command's own beside the reason, and with a
        // ticket's data beside it: the retry looks at the reason.
        let own = MutationDataDto::Ticket(manyhands::repository::TicketMutationDto {
            id: "01ARZ3NDEKTSV4RRFFQ69G5FC0".to_owned(),
            path: ".manyhands/tickets/01ARZ3NDEKTSV4RRFFQ69G5FC0/ticket.md".to_owned(),
            slug: None,
            unresolved: Vec::new(),
            rejected: Vec::new(),
        });
        for data in [None, Some(Box::new(own))] {
            busy.data = Some(MutationDataDto::Busy(BusyDto { reason, data }));
            let extra = failure_extra(&busy, false);
            assert!(
                extra.contains(&format!("Reason: {}\n", reason.as_str())),
                "{extra}"
            );
            assert!(extra.contains(hint), "{extra}");
            assert_eq!(
                crate::mutate::should_retry(&busy, request),
                retried,
                "{reason:?}"
            );
        }
    }
}
/// A busy answer that keeps the command's own data beside the reason is
/// shown as the command shows its data, and the lock follows.
#[test]
fn a_busy_reason_beside_the_commands_own_data_is_shown_after_it() {
    use manyhands::results::{RecoveryAction, RecoveryActionKind};
    let request = RequestId::new();
    let own = MutationDataDto::Ticket(manyhands::repository::TicketMutationDto {
        id: "01ARZ3NDEKTSV4RRFFQ69G5FC0".to_owned(),
        path: ".manyhands/tickets/01ARZ3NDEKTSV4RRFFQ69G5FC0/ticket.md".to_owned(),
        slug: None,
        unresolved: Vec::new(),
        rejected: Vec::new(),
    });
    let mut busy = Envelope::failure(
        "ticket save",
        Scope::default(),
        ResultCode::Busy,
        vec![RecoveryAction::new(
            RecoveryActionKind::RequestRetry,
            [("request_id", request.to_string().into())],
        )],
    );
    busy.data = Some(MutationDataDto::Busy(BusyDto {
        reason: BusyReason::RepositoryLease,
        data: Some(Box::new(own)),
    }));
    let output = crate::mutate::finish(
        false,
        crate::mutate::Driven::Executed {
            envelope: Box::new(busy),
            supplied: false,
        },
        |envelope| crate::render::prepare_output(false, envelope),
        |envelope, supplied| crate::render::mutation_output(false, envelope, supplied),
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("01ARZ3NDEKTSV4RRFFQ69G5FC0"), "{stderr}");
    assert!(stderr.contains("Reason: repository_lease\n"), "{stderr}");
    assert!(
        stderr.contains("hint: another call holds the repository's lease"),
        "{stderr}"
    );
    assert_eq!(stderr.matches("Reason:").count(), 1, "{stderr}");
}
#[test]
fn a_noop_says_already_applied() {
    let e = Envelope::mutation(
        "repo identity-set",
        Scope::default(),
        Outcome::Noop,
        ResultCode::AlreadyApplied,
    )
    .with_request_id("id");
    assert!(
        mutation_success(&e)
            .stdout
            .starts_with("Already applied; nothing changed.\n")
    );
}

fn republish_noop(scope: Scope) -> Envelope<PrepareDataDto> {
    Envelope::mutation(
        "item republish",
        scope,
        Outcome::Noop,
        ResultCode::AlreadyApplied,
    )
}

/// Controller ruling 2 of Task 10: the library offers no recovery action
/// that names a sync, so the human output says to run `item sync` first.
#[test]
fn the_no_op_republish_preview_says_to_run_item_sync_first() {
    let envelope = republish_noop(Scope {
        repository: Some("/work/repo".into()),
        item_id: Some("01ARZ3NDEKTSV4RRFFQ69G5FAW".into()),
        ..Scope::default()
    });
    let output = crate::render::prepare_output(false, &envelope);
    assert_eq!(output.status, 0);
    assert_eq!(
        stdout(&output),
        "Already applied; nothing changed.\n\
         next: manyhands-cli item sync --repo '/work/repo' --id 01ARZ3NDEKTSV4RRFFQ69G5FAW\n"
    );
    assert_eq!(
        stderr(&output),
        "note: no deletion of this item's published branch is recorded, so there is nothing to republish; run item sync first (add --request-id unless you run it at a terminal), which looks at the remote, then run the republish again.\n"
    );
}

#[test]
fn the_no_op_republish_preview_without_a_repository_still_says_to_run_item_sync() {
    let output = crate::render::prepare_output(false, &republish_noop(Scope::default()));
    assert_eq!(stdout(&output), "Already applied; nothing changed.\n");
    assert!(
        stderr(&output).contains("run item sync first"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_no_op_republish_preview_escapes_its_root_and_prints_no_raw_control() {
    let envelope = republish_noop(Scope {
        repository: Some("/work/it's\n\u{1b}[31m".into()),
        item_id: Some("01ARZ3NDEKTSV4RRFFQ69G5FAW".into()),
        ..Scope::default()
    });
    let output = crate::render::prepare_output(false, &envelope);
    no_raw_control(stdout(&output));
    no_raw_control(stderr(&output));
    assert!(stdout(&output).contains("--repo '/work/it'\\''s\\n\\u{1b}[31m'"));
}

#[test]
fn another_command_s_no_op_preview_and_json_are_c2_s() {
    let mut other = republish_noop(Scope::default());
    other.command = "repo identity-set".into();
    let output = crate::render::prepare_output(false, &other);
    assert_eq!(stdout(&output), "Already applied; nothing changed.\n");
    assert!(output.stderr.is_empty());
    let json = crate::render::prepare_output(true, &republish_noop(Scope::default()));
    assert!(json.stderr.is_empty());
    assert!(!stdout(&json).contains("item sync"));
}
