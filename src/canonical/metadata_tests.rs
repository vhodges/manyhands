use std::path::Path;

use serde_json::{Value, json};
use serde_yaml::Mapping;

use super::{
    MAX_METADATA_DEPTH, MetadataChange, MetadataKind, MetadataPatch, MetadataProblem,
    MetadataRefusal, MetadataVerb, is_never_unknown, is_owned_key,
};
use crate::canonical::{self, CanonicalItem, Document, Ticket};

const ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const OTHER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";

const KINDS: [MetadataKind; 3] = [
    MetadataKind::Document,
    MetadataKind::Ticket,
    MetadataKind::Comment,
];

fn set(key: &str, value: Value) -> (String, MetadataChange) {
    (key.to_owned(), MetadataChange::Set(value))
}

fn remove(key: &str) -> (String, MetadataChange) {
    (key.to_owned(), MetadataChange::Remove)
}

fn patch(entries: Vec<(String, MetadataChange)>) -> MetadataPatch {
    MetadataPatch { entries }
}

fn nested_list(depth: usize) -> Value {
    let mut value = json!(1);
    for _ in 0..depth {
        value = Value::Array(vec![value]);
    }
    value
}

fn parse(path: &str, source: &str) -> CanonicalItem {
    canonical::parse_item(Path::new(path), source).expect("the source parses")
}

fn parsed_ticket(source: &str) -> Ticket {
    match parse(&format!(".manyhands/tickets/{ID}/ticket.md"), source) {
        CanonicalItem::Ticket(ticket) => ticket,
        other => panic!("not a ticket: {other:?}"),
    }
}

fn front_matter_keys(source: &str) -> Vec<String> {
    let front = source
        .strip_prefix("---\n")
        .and_then(|rest| rest.split("\n---\n").next())
        .expect("front matter");
    let mapping: Mapping = serde_yaml::from_str(front).expect("front matter parses");
    mapping
        .keys()
        .map(|key| key.as_str().expect("string key").to_owned())
        .collect()
}

#[test]
fn owned_keys_are_the_ones_the_parser_takes_out() {
    // Each kind's file holds every key of table A with a valid value.
    let cases: [(MetadataKind, String, String, &[&str]); 3] = [
        (
            MetadataKind::Document,
            "docs/a.md".to_owned(),
            format!(
                "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: {ID}\ntitle: T\nextra: 1\n---\n"
            ),
            &["id", "title", "manyhands_managed", "manyhands_kind"],
        ),
        (
            MetadataKind::Ticket,
            format!(".manyhands/tickets/{ID}/ticket.md"),
            format!(
                "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {ID}\ntitle: T\ntype: task\nstatus: open\nproject: p\nteam: t\nclosed_at: 2026-09-30T12:34:56Z\nclosed_by: lin\nslug: a-b\nparent: {OTHER_ID}\ndeps: []\nextra: 1\n---\n"
            ),
            &[
                "id",
                "title",
                "type",
                "status",
                "project",
                "team",
                "closed_at",
                "closed_by",
                "manyhands_managed",
                "manyhands_kind",
            ],
        ),
        (
            MetadataKind::Comment,
            format!(".manyhands/comments/{OTHER_ID}/{ID}.md"),
            format!(
                "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: {ID}\nitem_id: {OTHER_ID}\nparent_id: 01ARZ3NDEKTSV4RRFFQ69G5FAX\ncreated_at: 2026-09-30T12:34:56Z\ncreated_by: Ada <a@b.c>\nauthor: Ada\nextra: 1\n---\n"
            ),
            &[
                "id",
                "item_id",
                "parent_id",
                "created_at",
                "created_by",
                "manyhands_managed",
                "manyhands_kind",
            ],
        ),
    ];
    for (kind, path, source, taken) in cases {
        let unknown = match parse(&path, &source) {
            CanonicalItem::Document(document) => document.unknown,
            CanonicalItem::Ticket(ticket) => ticket.unknown,
            CanonicalItem::Comment(comment) => comment.unknown,
        };
        for key in taken {
            assert!(
                !unknown.contains_key(*key),
                "{kind:?}: the parser leaves {key} in unknown"
            );
            assert!(is_owned_key(kind, key), "{kind:?}: {key} is not owned");
            assert!(
                is_never_unknown(kind, key),
                "{kind:?}: {key} may be unknown"
            );
        }
        assert!(unknown.contains_key("extra"), "{kind:?}: extra is kept");
        assert!(!is_owned_key(kind, "extra"));
        assert!(is_owned_key(kind, "manyhands_x"));
        assert!(!is_never_unknown(kind, "manyhands_x"));
    }
    // The keys table A names that stay in unknown.
    assert!(is_owned_key(MetadataKind::Comment, "author"));
    assert!(!is_never_unknown(MetadataKind::Comment, "author"));
    for key in ["slug", "parent", "deps"] {
        assert!(is_owned_key(MetadataKind::Ticket, key));
        assert!(is_never_unknown(MetadataKind::Ticket, key));
    }
    // The five field keys stay in unknown too, and are a ticket's alone.
    for key in canonical::FIELD_KEYS {
        assert!(is_owned_key(MetadataKind::Ticket, key), "{key}");
        assert!(is_never_unknown(MetadataKind::Ticket, key), "{key}");
        for kind in [MetadataKind::Document, MetadataKind::Comment] {
            assert!(!is_owned_key(kind, key), "{kind:?}: {key} is owned");
            assert!(!is_never_unknown(kind, key), "{kind:?}: {key} is named");
        }
    }
    assert!(!is_owned_key(MetadataKind::Document, "status"));
    assert!(is_never_unknown(MetadataKind::Ticket, "status"));
    assert!(is_never_unknown(MetadataKind::Document, "title"));
}

#[test]
fn a_patch_is_refused_at_its_first_bad_entry() {
    use MetadataKind::{Comment, Document, Ticket};
    use MetadataRefusal::*;
    use MetadataVerb::{Create, Save};

    let mut rows: Vec<(
        MetadataKind,
        MetadataVerb,
        MetadataPatch,
        &str,
        MetadataRefusal,
    )> = vec![
        (
            Document,
            Save,
            patch(vec![set("", json!(1))]),
            "",
            InvalidKey,
        ),
        (
            Document,
            Save,
            patch(vec![set("a\u{7}b", json!(1))]),
            "a\u{7}b",
            InvalidKey,
        ),
        (
            Document,
            Save,
            patch(vec![set("a=b", json!(1))]),
            "a=b",
            InvalidKey,
        ),
        (
            Ticket,
            Save,
            patch(vec![set("status", json!("x"))]),
            "status",
            OwnedKey,
        ),
        (
            Document,
            Save,
            patch(vec![set("title", json!("x"))]),
            "title",
            OwnedKey,
        ),
        (
            Comment,
            Create,
            patch(vec![set("author", json!("x"))]),
            "author",
            OwnedKey,
        ),
        (
            Document,
            Save,
            patch(vec![remove("manyhands_x")]),
            "manyhands_x",
            OwnedKey,
        ),
        (
            Ticket,
            Create,
            patch(vec![set("manyhands_x", json!(1))]),
            "manyhands_x",
            OwnedKey,
        ),
        (
            Comment,
            Save,
            patch(vec![set("manyhands_x", json!(1))]),
            "manyhands_x",
            OwnedKey,
        ),
        (
            Ticket,
            Save,
            patch(vec![set("a", json!(1)), remove("a")]),
            "a",
            RepeatedKey,
        ),
        (
            Ticket,
            Save,
            patch(vec![set("a", json!(1)), set("a", json!(2))]),
            "a",
            RepeatedKey,
        ),
        (
            Document,
            Create,
            patch(vec![remove("a")]),
            "a",
            RemoveOnCreate,
        ),
        (
            Document,
            Create,
            patch(vec![set("a", Value::Null)]),
            "a",
            NullSet,
        ),
        (
            Document,
            Save,
            patch(vec![set("a", nested_list(MAX_METADATA_DEPTH + 1))]),
            "a",
            TooDeep,
        ),
        (
            Document,
            Save,
            patch(vec![set(
                "a",
                json!({"x": nested_list(MAX_METADATA_DEPTH)}),
            )]),
            "a",
            TooDeep,
        ),
        (
            Document,
            Save,
            patch(vec![set("good", json!(1)), set("", json!(1))]),
            "",
            InvalidKey,
        ),
    ];
    for key in canonical::FIELD_KEYS {
        for verb in [Create, Save] {
            rows.push((
                Ticket,
                verb,
                patch(vec![set(key, json!("x"))]),
                key,
                OwnedKey,
            ));
        }
    }
    for (kind, verb, patch, key, refusal) in rows {
        assert_eq!(
            patch.check(kind, verb),
            Err(MetadataProblem {
                key: key.to_owned(),
                refusal
            }),
            "{kind:?} {verb:?} {patch:?}"
        );
    }

    let accepted: Vec<(MetadataVerb, MetadataPatch)> = vec![
        (Create, patch(vec![])),
        (Create, patch(vec![set("a", json!([null]))])),
        (Create, patch(vec![set("a", json!({"b": null}))])),
        (Save, patch(vec![set("a", nested_list(MAX_METADATA_DEPTH))])),
        (Save, patch(vec![remove("a"), set("b", json!(1))])),
        (Create, patch(vec![set("a b", json!("c"))])),
    ];
    for kind in KINDS {
        for (verb, patch) in &accepted {
            assert_eq!(
                patch.check(kind, *verb),
                Ok(()),
                "{kind:?} {verb:?} {patch:?}"
            );
        }
    }
}

#[test]
fn values_read_back_as_written() {
    let values: Vec<Value> = vec![
        json!("06"),
        json!("true"),
        json!("null"),
        json!("~"),
        json!(""),
        json!("1e3"),
        json!("2026-12-04"),
        json!("a\nb"),
        json!("\u{0}"),
        json!(3),
        json!(-2),
        json!(u64::MAX),
        json!(1.0),
        json!(2.5),
        json!(-0.0),
        json!(true),
        json!([1, "x", null]),
        json!({"b": 1, "a": {"d": 2, "c": 3}}),
        nested_list(MAX_METADATA_DEPTH),
    ];
    for value in values {
        let patch = patch(vec![set("k", value.clone())]);
        assert_eq!(
            patch.check(MetadataKind::Document, MetadataVerb::Create),
            Ok(()),
            "{value}"
        );
        let mut unknown = Mapping::new();
        patch.apply(&mut unknown);
        let document = CanonicalItem::Document(Document {
            id: ID.parse().unwrap(),
            title: "T".to_owned(),
            body: "body\n".to_owned(),
            unknown: unknown.clone(),
        });
        let source = canonical::serialize_item(&document).expect("serializes");
        let CanonicalItem::Document(read) = parse("docs/a.md", &source) else {
            panic!("not a document");
        };
        assert_eq!(read.unknown, unknown, "{value}");

        let stored = &read.unknown[serde_yaml::Value::String("k".to_owned())];
        match &value {
            Value::Number(number) if number.is_f64() => {
                let serde_yaml::Value::Number(read) = stored else {
                    panic!("not a number: {stored:?}");
                };
                assert!(read.is_f64(), "{value} is not read back as a float");
            }
            Value::Number(number) => {
                let serde_yaml::Value::Number(read) = stored else {
                    panic!("not a number: {stored:?}");
                };
                assert!(read.is_i64() || read.is_u64(), "{number} is not an integer");
            }
            _ => {}
        }
    }

    // Nested map keys are in byte order, whatever order the caller built.
    let patch = patch(vec![set("k", json!({"b": 1, "a": {"d": 2, "c": 3}}))]);
    let mut unknown = Mapping::new();
    patch.apply(&mut unknown);
    let text = serde_yaml::to_string(&unknown).unwrap();
    assert_eq!(text, "k:\n  a:\n    c: 3\n    d: 2\n  b: 1\n");
}

#[test]
fn apply_keeps_places_and_appends_new_keys() {
    let source = format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {ID}\ntitle: T\ntype: task\nstatus: open\nwave: '02'\nx: 1\ncycle: C1\nnested:\n  b: 1\n  a: 2\n---\n\nBody.\n"
    );
    let mut ticket = parsed_ticket(&source);
    let before = ticket.unknown.clone();
    let patch = patch(vec![
        set("wave", json!("03")),
        remove("x"),
        set("component", json!("parser")),
        set("nested", json!({"a": 2, "b": 1})),
    ]);
    assert_eq!(
        patch.check(MetadataKind::Ticket, MetadataVerb::Save),
        Ok(())
    );
    patch.apply(&mut ticket.unknown);
    assert_ne!(ticket.unknown, before);
    let written = canonical::serialize_item(&CanonicalItem::Ticket(ticket)).unwrap();
    assert_eq!(
        front_matter_keys(&written),
        [
            "wave",
            "cycle",
            "nested",
            "component",
            "id",
            "title",
            "type",
            "status",
            "manyhands_managed",
            "manyhands_kind"
        ]
    );
    assert!(written.contains("wave: '03'\n"), "{written}");
    // An equal value is left as stored (R-19).
    assert!(written.contains("nested:\n  b: 1\n  a: 2\n"), "{written}");

    // Removing an absent key changes nothing.
    let mut unknown = before.clone();
    super::MetadataPatch {
        entries: vec![remove("absent")],
    }
    .apply(&mut unknown);
    assert_eq!(unknown, before);
}

#[test]
fn the_digest_text_is_canonical() {
    let one = patch(vec![
        set("b", json!({"y": 1, "x": [true, null]})),
        remove("a"),
    ]);
    assert_eq!(
        one.digest_text(),
        r#"[["b",{"x":[true,null],"y":1}],["a",null]]"#
    );

    let mut other_order = serde_json::Map::new();
    other_order.insert("x".to_owned(), json!([true, null]));
    other_order.insert("y".to_owned(), json!(1));
    let other = patch(vec![set("b", Value::Object(other_order)), remove("a")]);
    assert_eq!(other.digest_text(), one.digest_text());

    assert_eq!(MetadataPatch::default().digest_text(), "[]");
    assert!(MetadataPatch::default().is_empty());
    assert!(!one.is_empty());
}
