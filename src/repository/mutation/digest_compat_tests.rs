//! Replay across the upgrade: a request without metadata digests exactly
//! as it did before the patch existed (design C, Digests; R-2). A request
//! recorded by an earlier release and retried after the upgrade would
//! otherwise answer `request_mismatch` instead of replaying.

use std::path::PathBuf;

use super::{
    Binding, CommentAddBinding, CommentAddInput, DocumentBinding, DocumentCreateInput,
    DocumentMoveInput, DocumentSaveInput, TicketBinding, TicketCreateInput, TicketSaveInput,
    identity::{DigestSalt, IntentDigest, ScopeKey},
};
use crate::{
    canonical::{
        ItemId,
        metadata::{MetadataChange, MetadataPatch},
    },
    repository::{
        AuthoringKind, DocumentDraft, RelationshipWrite, RequestId, TicketDraft, TicketFieldsWrite,
    },
};

const REQUEST: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX1";
const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA1";
const DEPENDENCY: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA2";
const PARENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FA3";
const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD1";
const COMMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC1";

fn item(id: &str) -> ItemId {
    id.parse().unwrap()
}

fn digest_of(binding: &dyn Binding) -> String {
    let scope = ScopeKey::from_stored("/fixed/root");
    binding
        .fields(IntentDigest::builder(
            DigestSalt::Request(RequestId::parse(REQUEST).unwrap()),
            binding.command().name(),
            &scope,
            &binding.target(),
        ))
        .finish()
        .to_string()
}

fn ticket_draft() -> TicketDraft {
    TicketDraft {
        title: "A ticket".to_owned(),
        ticket_type: "task".to_owned(),
        status: "open".to_owned(),
        project: Some("project".to_owned()),
        team: None,
        body: "Body.\n".to_owned(),
    }
}

fn document_draft() -> DocumentDraft {
    DocumentDraft {
        title: "A document".to_owned(),
        body: "Body.\n".to_owned(),
    }
}

#[test]
fn requests_without_metadata_digest_as_before() {
    let root = PathBuf::from("/fixed/root");
    let ticket_create = TicketBinding::from(TicketCreateInput {
        root: root.clone(),
        id: item(TICKET),
        draft: ticket_draft(),
        deps: vec![DEPENDENCY.to_owned()],
        parent: Some(PARENT.to_owned()),
        initials: Some("tt".to_owned()),
        metadata: Default::default(),
        fields: Default::default(),
    });
    let ticket_save = TicketBinding::from(TicketSaveInput {
        root: root.clone(),
        id: item(TICKET),
        draft: ticket_draft(),
        deps: RelationshipWrite::Set(vec![DEPENDENCY.to_owned()]),
        parent: RelationshipWrite::Set(PARENT.to_owned()),
        observation: "observation-token".to_owned(),
        metadata: Default::default(),
        fields: Default::default(),
    });
    let document_create = DocumentBinding::from(DocumentCreateInput {
        root: root.clone(),
        id: item(DOCUMENT),
        path: PathBuf::from("docs/a.md"),
        draft: document_draft(),
        metadata: Default::default(),
    });
    let document_save = DocumentBinding::from(DocumentSaveInput {
        root: root.clone(),
        id: item(DOCUMENT),
        draft: document_draft(),
        observation: Some("observation-token".to_owned()),
        metadata: Default::default(),
    });
    let document_move = DocumentBinding::from(DocumentMoveInput {
        root: root.clone(),
        id: item(DOCUMENT),
        observation: Some("observation-token".to_owned()),
        destination_path: PathBuf::from("docs/b.md"),
        destination_observation: "destination-token".to_owned(),
    });
    let comment_add = CommentAddBinding::from(CommentAddInput {
        root,
        kind: AuthoringKind::Ticket,
        id: item(TICKET),
        comment_id: item(COMMENT),
        parent_id: None,
        body: "A comment.\n".to_owned(),
        created_by: None,
        metadata: Default::default(),
    });

    let digests = [
        ("ticket create", digest_of(&ticket_create)),
        ("ticket save", digest_of(&ticket_save)),
        ("document create", digest_of(&document_create)),
        ("document save", digest_of(&document_save)),
        ("document move", digest_of(&document_move)),
        ("comment add", digest_of(&comment_add)),
    ];
    let expected = [
        (
            "ticket create",
            "74e28be58f73c20cba0fc2ff21e8d429b17690907b0bef0da3e2f9560260feff",
        ),
        (
            "ticket save",
            "78781e770394a88e63454b5f36906064584cd59e6c5c4e440b2a7e52f02980c0",
        ),
        (
            "document create",
            "5bf963e3ef356eecee27dfe3d58ee9dccda7c45d492f6cc0d9dc95d905916c52",
        ),
        (
            "document save",
            "6e5293f43e135ad7718890b9bda520e55ebf0e71ef16028e864e73cec8eb5e4e",
        ),
        (
            "document move",
            "d24ddda04b7433eb8cca2656bbe518a16d5f3928f9f0afcc515f10d9ad247766",
        ),
        (
            "comment add",
            "4dc4f815b0241c0df122fcc773cfb79393eed91ad167a720ec2ba7cb582c9260",
        ),
    ];
    for ((name, actual), (expected_name, expected)) in digests.iter().zip(expected) {
        assert_eq!(*name, expected_name);
        assert_eq!(actual, expected, "{name}");
    }
}

fn fields_create(fields: TicketFieldsWrite) -> String {
    digest_of(&TicketBinding::from(TicketCreateInput {
        root: PathBuf::from("/fixed/root"),
        id: item(TICKET),
        draft: ticket_draft(),
        deps: vec![DEPENDENCY.to_owned()],
        parent: Some(PARENT.to_owned()),
        initials: Some("tt".to_owned()),
        metadata: Default::default(),
        fields,
    }))
}

/// A create that carries `fields` and a project-defined `wave` key.
fn fields_and_metadata_create(fields: TicketFieldsWrite) -> String {
    digest_of(&TicketBinding::from(TicketCreateInput {
        root: PathBuf::from("/fixed/root"),
        id: item(TICKET),
        draft: ticket_draft(),
        deps: vec![DEPENDENCY.to_owned()],
        parent: Some(PARENT.to_owned()),
        initials: Some("tt".to_owned()),
        metadata: MetadataPatch {
            entries: vec![(
                "wave".to_owned(),
                MetadataChange::Set(serde_json::json!("07")),
            )],
        },
        fields,
    }))
}

fn fields_save(fields: TicketFieldsWrite) -> String {
    digest_of(&TicketBinding::from(TicketSaveInput {
        root: PathBuf::from("/fixed/root"),
        id: item(TICKET),
        draft: ticket_draft(),
        deps: RelationshipWrite::Set(vec![DEPENDENCY.to_owned()]),
        parent: RelationshipWrite::Set(PARENT.to_owned()),
        observation: "observation-token".to_owned(),
        metadata: Default::default(),
        fields,
    }))
}

/// The three fields are part of a request's digest only when it carries
/// them (R-8): none digests as before, and each setting, clearing and value
/// is its own request.
#[test]
fn requests_with_fields_digest_each_only_when_present() {
    use RelationshipWrite::{Clear, Set};
    let queue = |write| TicketFieldsWrite {
        queue: write,
        ..Default::default()
    };
    let priority = |write| TicketFieldsWrite {
        priority: write,
        ..Default::default()
    };
    let assignee = |write| TicketFieldsWrite {
        assignee: write,
        ..Default::default()
    };
    // The digests `requests_without_metadata_digest_as_before` pins.
    assert_eq!(
        fields_create(TicketFieldsWrite::default()),
        "74e28be58f73c20cba0fc2ff21e8d429b17690907b0bef0da3e2f9560260feff"
    );
    assert_eq!(
        fields_save(TicketFieldsWrite::default()),
        "78781e770394a88e63454b5f36906064584cd59e6c5c4e440b2a7e52f02980c0"
    );

    let identity = "Ada Lovelace <ada@example.com>".to_owned();
    let mut create = vec![
        TicketFieldsWrite::default(),
        queue(Set("implementation".to_owned())),
        queue(Set("review".to_owned())),
        priority(Set(1)),
        priority(Set(2)),
        assignee(Set(identity.clone())),
        assignee(Set("Grace Hopper <grace@example.com>".to_owned())),
        // The same text under another key is another request.
        queue(Set("1".to_owned())),
        TicketFieldsWrite {
            queue: Set("implementation".to_owned()),
            priority: Set(1),
            assignee: Set(identity),
        },
    ];
    let digests: Vec<String> = create.drain(..).map(fields_create).collect();
    let mut save_fields = vec![
        TicketFieldsWrite::default(),
        queue(Set("implementation".to_owned())),
        queue(Clear),
        priority(Set(1)),
        priority(Set(2)),
        priority(Clear),
        assignee(Set("Ada Lovelace <ada@example.com>".to_owned())),
        assignee(Clear),
        TicketFieldsWrite {
            queue: Clear,
            priority: Clear,
            assignee: Clear,
        },
    ];
    let saves: Vec<String> = save_fields.drain(..).map(fields_save).collect();
    // A create setting all three, and a save clearing all three, are pinned
    // as the requests without fields are: a change to how `fields_field`
    // encodes them, or to where it sits in the digest, shows here.
    assert_eq!(
        digests[8],
        "8e3337635bf1178285c382b08f414f3249e9bb6cabd904703530e10c7d59d342"
    );
    assert_eq!(
        saves[8],
        "cdc1fde31564b13ee4bf4b211ac2e8384f242a7d2a1d2d795f7ba406c7641b96"
    );
    // A request that carries both the fields and a metadata key. This is
    // the pin that catches a swap of `fields_field` and `metadata_field`:
    // the requests above carry no metadata, so the swap changes none of them.
    let both = TicketFieldsWrite {
        queue: Set("implementation".to_owned()),
        priority: Set(1),
        assignee: Set("Ada Lovelace <ada@example.com>".to_owned()),
    };
    assert_eq!(
        fields_and_metadata_create(both),
        "9d73b24a7379037fa44a23566018aa290f6e31ecab79999055c6be7d71c69ae1"
    );
    for set in [&digests, &saves] {
        for (index, digest) in set.iter().enumerate() {
            assert!(
                !set[..index].contains(digest),
                "digest {index} repeats an earlier one"
            );
        }
    }
}
