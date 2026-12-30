//! The version 2 file format against committed golden files, and the
//! version 1 reader against the version 1 files.

use manyhands::drafts::{DraftFields, UnreadableReason, codec};
use std::path::PathBuf;

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/drafts")
        .join(name);
    std::fs::read(path).expect("fixture")
}

fn reason(bytes: &[u8]) -> UnreadableReason {
    match codec::decode(bytes) {
        Ok(_) => panic!("expected the bytes to be unreadable"),
        Err(reason) => reason,
    }
}

#[test]
fn golden_files_decode_and_encode_to_the_same_bytes() {
    for name in ["v2-ticket.json", "v2-document.json", "v2-comment.json"] {
        let bytes = fixture(name);
        let draft = match codec::decode(&bytes) {
            Ok(draft) => draft,
            Err(_) => panic!("{name} must decode"),
        };
        assert!(codec::encode(&draft) == bytes, "{name} must round-trip");
    }
}

/// A ticket draft's queue, priority and assignee.
fn three(fields: &DraftFields) -> [Option<String>; 3] {
    match fields {
        DraftFields::Ticket {
            queue,
            priority,
            assignee,
            ..
        } => [queue.clone(), priority.clone(), assignee.clone()],
        _ => panic!("a ticket draft has ticket fields"),
    }
}

fn some(text: &[Option<&str>; 3]) -> [Option<String>; 3] {
    text.map(|value| value.map(str::to_owned))
}

#[test]
fn version_1_files_are_read_and_written_as_version_2() {
    for kind in ["document", "comment"] {
        let draft = match codec::decode(&fixture(&format!("v1-{kind}.json"))) {
            Ok(draft) => draft,
            Err(_) => panic!("v1-{kind}.json must decode"),
        };
        assert!(
            codec::encode(&draft) == fixture(&format!("v2-{kind}.json")),
            "v1-{kind}.json is written as its v2 file"
        );
    }
    // The ticket's base source is not a whole ticket, so nothing is taken
    // from it: the three stay absent and the draft stays readable.
    let draft = match codec::decode(&fixture("v1-ticket.json")) {
        Ok(draft) => draft,
        Err(_) => panic!("v1-ticket.json must decode"),
    };
    assert_eq!(three(&draft.current), [None, None, None]);
    assert_eq!(
        three(&draft.base.as_ref().expect("a base").fields),
        [None, None, None]
    );
    let bytes = codec::encode(&draft);
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(value["version"], 2);
    match codec::decode(&bytes) {
        Ok(again) => assert!(again == draft, "version 2 reads back the same draft"),
        Err(_) => panic!("the version 2 encoding must decode"),
    }
}

/// A whole ticket file, as a base's source, holding `extra` front matter.
fn ticket_source(extra: &str) -> String {
    format!(
        "---\nid: 01M5CS4MJ0G7B0MPJD0KN0QMYA\ntitle: Old\ntype: task\nstatus: open\n{extra}manyhands_managed: true\nmanyhands_kind: ticket\n---\n"
    )
}

#[test]
fn a_version_1_ticket_draft_takes_its_fields_from_its_base_source() {
    let ada = "Ada Lovelace <ada@example.com>";
    let held = format!("queue: implementation\npriority: 2\nassignee: {ada}\n");
    let invalid = format!("queue: implementation\npriority: x\nassignee: {ada}\n");
    // (label, version, source's front matter, base.fields keys, then the
    // base's three and the current's three that the decode gives)
    let cases = [
        (
            "held",
            1,
            held.clone(),
            some(&[Some("implementation"), Some("2"), Some(ada)]),
            some(&[Some("implementation"), Some("2"), Some(ada)]),
        ),
        (
            "an invalid priority stays absent",
            1,
            invalid,
            some(&[Some("implementation"), None, Some(ada)]),
            some(&[Some("implementation"), None, Some(ada)]),
        ),
        (
            "a version 2 file is never filled",
            2,
            held,
            some(&[Some("implementation"), Some("2"), Some(ada)]),
            some(&[None, None, None]),
        ),
    ];
    for (label, version, front, base_three, current_three) in cases {
        let mut value: serde_json::Value =
            serde_json::from_slice(&fixture("v1-ticket.json")).unwrap();
        value["version"] = serde_json::json!(version);
        value["base"]["source"] = serde_json::json!(ticket_source(&front));
        if version == 2 {
            // As a version 2 file holds them: the base's three and a current
            // that cleared its queue.
            value["base"]["fields"]["queue"] = serde_json::json!("implementation");
            value["base"]["fields"]["priority"] = serde_json::json!("2");
            value["base"]["fields"]["assignee"] = serde_json::json!(ada);
            value["current"]["queue"] = serde_json::Value::Null;
        }
        let draft = match codec::decode(&serde_json::to_vec(&value).unwrap()) {
            Ok(draft) => draft,
            Err(_) => panic!("{label}: the file must decode"),
        };
        assert_eq!(
            three(&draft.base.as_ref().expect("a base").fields),
            base_three,
            "{label}: base"
        );
        assert_eq!(three(&draft.current), current_three, "{label}: current");
    }
}

#[test]
fn a_newer_version_is_reported_with_its_number() {
    assert_eq!(
        reason(&fixture("v3-ticket.json")),
        UnreadableReason::NewerFormat { version: 3 }
    );
}

#[test]
fn damaged_bytes_are_damaged() {
    let ticket = fixture("v1-ticket.json");
    let text = String::from_utf8(ticket.clone()).unwrap();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        (
            "missing format",
            text.replace("\"format\": \"manyhands-draft\",", "")
                .into_bytes(),
        ),
        (
            "other format",
            text.replace("manyhands-draft", "other").into_bytes(),
        ),
        ("invalid json", b"not json".to_vec()),
        ("truncated", ticket[..40].to_vec()),
        ("invalid utf-8", vec![0xff, 0xfe, 0xfd]),
        (
            "item id not a ulid",
            text.replacen("\"item_id\": \"", "\"item_id\": \"x", 1)
                .into_bytes(),
        ),
    ];
    for (label, bytes) in cases {
        assert_eq!(reason(&bytes), UnreadableReason::Damaged, "{label}");
    }
}

/// Times the parser accepts but that leave the range a draft file can hold
/// once taken to UTC: one past year 9999 (which would panic the
/// conversion) and one before year 0 (which could never be written again).
const OUT_OF_RANGE_TIMES: [&str; 2] = ["9999-12-31T23:59:59-01:00", "0000-01-01T00:30:00+01:00"];

#[test]
fn a_time_out_of_range_in_utc_is_damaged() {
    let text = String::from_utf8(fixture("v1-document.json")).unwrap();
    for time in OUT_OF_RANGE_TIMES {
        for field in ["created_at", "flushed_at"] {
            let bytes = text
                .replacen(
                    &format!("\"{field}\": \"2026-10-14T17:46:40Z\""),
                    &format!("\"{field}\": \"{time}\""),
                    1,
                )
                .into_bytes();
            assert!(bytes != text.as_bytes(), "{field} must be replaced");
            assert_eq!(reason(&bytes), UnreadableReason::Damaged, "{field} {time}");
        }
    }
}

/// The same times in a file in the folder list as damaged, and the file
/// stays as it was.
#[test]
fn a_file_with_a_time_out_of_range_is_listed_damaged_and_kept() {
    use crate::support::{drafts, list, store};
    use manyhands::drafts::Entry;

    let text = String::from_utf8(fixture("v1-document.json")).unwrap();
    for time in OUT_OF_RANGE_TIMES {
        let data = tempfile::tempdir().unwrap();
        let store = store(data.path());
        let bytes = text
            .replacen("\"2026-10-14T17:46:40Z\"", &format!("\"{time}\""), 1)
            .into_bytes();
        let id = match codec::decode(&fixture("v1-document.json")) {
            Ok(draft) => draft.id,
            Err(_) => panic!("the fixture decodes"),
        };
        let path = drafts(data.path()).join(format!("{id}.json"));
        std::fs::write(&path, &bytes).unwrap();
        let listed = list(&store);
        assert_eq!(listed.len(), 1, "{time}");
        assert!(
            matches!(
                listed[0].entry,
                Entry::Unreadable(UnreadableReason::Damaged)
            ),
            "{time}"
        );
        assert!(
            std::fs::read(&path).unwrap() == bytes,
            "{time}: kept byte for byte"
        );
    }
}

/// A version 1 file is listed readable and left alone until the holder of
/// its claim writes it, which writes version 2.
#[test]
fn a_version_1_file_is_kept_until_its_holder_writes_it() {
    use crate::support::{claim, drafts, list, store};
    use manyhands::drafts::Entry;

    let original = fixture("v1-ticket.json");
    let id = match codec::decode(&original) {
        Ok(draft) => draft.id,
        Err(_) => panic!("the fixture decodes"),
    };
    let data = tempfile::tempdir().unwrap();
    let store = store(data.path());
    let path = drafts(data.path()).join(format!("{id}.json"));
    std::fs::write(&path, &original).unwrap();
    let listed = list(&store);
    assert_eq!(listed.len(), 1);
    assert!(matches!(listed[0].entry, Entry::Draft(_)), "readable");
    assert!(std::fs::read(&path).unwrap() == original, "kept by a list");
    let mut claim = claim(&store, id);
    assert!(std::fs::read(&path).unwrap() == original, "kept by a claim");
    // The fixture's revision is 7; the holder writes it again, unchanged.
    let (current, base) = (claim.draft().current.clone(), claim.draft().base.clone());
    claim.write(7, current, base).expect("the holder writes");
    let written = std::fs::read(&path).unwrap();
    let value: serde_json::Value = serde_json::from_slice(&written).unwrap();
    assert_eq!(value["version"], 2);
    assert!(codec::decode(&written).is_ok(), "it decodes as version 2");
}
