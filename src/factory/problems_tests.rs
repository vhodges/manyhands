use super::{DefinitionProblemCode, DefinitionProblemCode as Code};

/// Every code of design Part A's problem table: its published text and
/// whether it invalidates its file.
const TABLE: [(Code, &str, bool); 28] = [
    (Code::NotRegular, "not_regular", true),
    (Code::TooLarge, "too_large", true),
    (Code::NotUtf8, "not_utf8", true),
    (Code::UnexpectedPath, "unexpected_path", false),
    (Code::MalformedToml, "malformed_toml", true),
    (Code::MissingFrontMatter, "missing_front_matter", true),
    (Code::MalformedFrontMatter, "malformed_front_matter", true),
    (Code::BlankPrompt, "blank_prompt", true),
    (Code::InvalidAgentName, "invalid_agent_name", true),
    (Code::UnknownKey, "unknown_key", true),
    (Code::MissingKey, "missing_key", true),
    (Code::EmptyList, "empty_list", true),
    (Code::InvalidValue, "invalid_value", true),
    (Code::DuplicateValue, "duplicate_value", true),
    (Code::UnknownStatus, "unknown_status", true),
    (Code::InvalidQueue, "invalid_queue", true),
    (Code::InvalidIdentity, "invalid_identity", true),
    (Code::InvalidPriority, "invalid_priority", true),
    (Code::InvalidUrl, "invalid_url", true),
    (Code::CloseOnReserved, "close_on_reserved", true),
    (Code::DuplicateClose, "duplicate_close", true),
    (Code::ReservedStatus, "reserved_status", true),
    (Code::OwnedKey, "owned_key", true),
    (Code::ConflictingConditions, "conflicting_conditions", true),
    (Code::UnknownAgent, "unknown_agent", true),
    (Code::InvalidPlaceholder, "invalid_placeholder", true),
    (Code::WorkflowMissing, "workflow_missing", true),
    (Code::UnmatchedUrl, "unmatched_url", false),
];

#[test]
fn every_code_has_its_text_and_its_invalidation() {
    for (code, text, invalidates) in TABLE {
        assert_eq!(code.as_str(), text);
        assert_eq!(code.invalidates(), invalidates, "{text}");
    }
    assert_eq!(DefinitionProblemCode::ALL.len(), TABLE.len());
    for (code, _, _) in TABLE {
        assert!(DefinitionProblemCode::ALL.contains(&code), "{code:?}");
    }
    let mut texts: Vec<_> = TABLE.iter().map(|row| row.1).collect();
    texts.sort_unstable();
    texts.dedup();
    assert_eq!(texts.len(), TABLE.len());
}
