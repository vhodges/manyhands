//! The closed enumeration of definition problems and a problem's shape.

/// What is wrong with a definition file, by code. The set is closed and
/// published; a new problem is a new value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DefinitionProblemCode {
    /// A definition path whose entry is not a regular, non-executable blob.
    NotRegular,
    /// A definition file over the size limit.
    TooLarge,
    /// A definition file that is not valid UTF-8.
    NotUtf8,
    /// Another path under `.manyhands/factory/`; invalidates nothing.
    UnexpectedPath,
    /// A workflow that is not TOML.
    MalformedToml,
    /// An agent without front matter.
    MissingFrontMatter,
    /// An agent whose front matter is not a YAML mapping.
    MalformedFrontMatter,
    /// An agent with a blank prompt body.
    BlankPrompt,
    /// An agent file whose stem is not a valid name.
    InvalidAgentName,
    /// A key the file does not allow.
    UnknownKey,
    /// A required key that is absent.
    MissingKey,
    /// A list that must not be empty.
    EmptyList,
    /// A value of the wrong type or form.
    InvalidValue,
    /// A value given twice where each must be distinct.
    DuplicateValue,
    /// A status the workflow does not list.
    UnknownStatus,
    /// A queue name that is not valid.
    InvalidQueue,
    /// An identity that is not valid.
    InvalidIdentity,
    /// A priority out of range.
    InvalidPriority,
    /// A URL in `serves` that is not an SSH URL.
    InvalidUrl,
    /// `close` attached to a reserved status.
    CloseOnReserved,
    /// `close` attached to more than one status.
    DuplicateClose,
    /// A status the agent may not set because it is reserved.
    ReservedStatus,
    /// A metadata condition on a key Manyhands owns.
    OwnedKey,
    /// Two `take` conditions that cannot both hold.
    ConflictingConditions,
    /// `changed_since` naming an agent the set does not have.
    UnknownAgent,
    /// A prompt placeholder that is not one of the seven.
    InvalidPlaceholder,
    /// Agent files and no workflow; invalidates the set.
    WorkflowMissing,
    /// A `serves` URL that matches no registration; invalidates nothing.
    UnmatchedUrl,
}

impl DefinitionProblemCode {
    /// Every code, in the order of the design's problem table.
    pub const ALL: [DefinitionProblemCode; 28] = [
        Self::NotRegular,
        Self::TooLarge,
        Self::NotUtf8,
        Self::UnexpectedPath,
        Self::MalformedToml,
        Self::MissingFrontMatter,
        Self::MalformedFrontMatter,
        Self::BlankPrompt,
        Self::InvalidAgentName,
        Self::UnknownKey,
        Self::MissingKey,
        Self::EmptyList,
        Self::InvalidValue,
        Self::DuplicateValue,
        Self::UnknownStatus,
        Self::InvalidQueue,
        Self::InvalidIdentity,
        Self::InvalidPriority,
        Self::InvalidUrl,
        Self::CloseOnReserved,
        Self::DuplicateClose,
        Self::ReservedStatus,
        Self::OwnedKey,
        Self::ConflictingConditions,
        Self::UnknownAgent,
        Self::InvalidPlaceholder,
        Self::WorkflowMissing,
        Self::UnmatchedUrl,
    ];

    /// The published snake-case text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotRegular => "not_regular",
            Self::TooLarge => "too_large",
            Self::NotUtf8 => "not_utf8",
            Self::UnexpectedPath => "unexpected_path",
            Self::MalformedToml => "malformed_toml",
            Self::MissingFrontMatter => "missing_front_matter",
            Self::MalformedFrontMatter => "malformed_front_matter",
            Self::BlankPrompt => "blank_prompt",
            Self::InvalidAgentName => "invalid_agent_name",
            Self::UnknownKey => "unknown_key",
            Self::MissingKey => "missing_key",
            Self::EmptyList => "empty_list",
            Self::InvalidValue => "invalid_value",
            Self::DuplicateValue => "duplicate_value",
            Self::UnknownStatus => "unknown_status",
            Self::InvalidQueue => "invalid_queue",
            Self::InvalidIdentity => "invalid_identity",
            Self::InvalidPriority => "invalid_priority",
            Self::InvalidUrl => "invalid_url",
            Self::CloseOnReserved => "close_on_reserved",
            Self::DuplicateClose => "duplicate_close",
            Self::ReservedStatus => "reserved_status",
            Self::OwnedKey => "owned_key",
            Self::ConflictingConditions => "conflicting_conditions",
            Self::UnknownAgent => "unknown_agent",
            Self::InvalidPlaceholder => "invalid_placeholder",
            Self::WorkflowMissing => "workflow_missing",
            Self::UnmatchedUrl => "unmatched_url",
        }
    }

    /// Whether a problem of this code makes its file (or, for
    /// `workflow_missing`, its set) invalid.
    pub const fn invalidates(self) -> bool {
        !matches!(self, Self::UnexpectedPath | Self::UnmatchedUrl)
    }
}

/// One fault in a definition file: the file's path, the code and the dotted
/// location in the file (`take[1].status`), or `None` for the whole file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefinitionProblem {
    pub path: String,
    pub code: DefinitionProblemCode,
    pub key: Option<String>,
}
