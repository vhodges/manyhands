//! Version 1 canonical configuration and Markdown domain contracts.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fmt,
    path::{Component, Path, PathBuf},
    str::FromStr,
};

use serde_yaml::{Mapping, Value};
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

pub mod fields;
pub mod metadata;

pub use fields::{
    FieldProblemCode, PRIORITY_MAX, TicketFields, WorkerRecord, is_valid_identity,
    is_valid_priority, is_valid_queue, ticket_fields,
};

pub const CONFIG_PATH: &str = ".manyhands/config.toml";

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ItemId(ulid::Ulid);

impl ItemId {
    pub fn generate() -> Self {
        Self(ulid::Ulid::new())
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl FromStr for ItemId {
    type Err = ValidationProblem;

    fn from_str(source: &str) -> Result<Self, Self::Err> {
        const CROCKFORD_BASE32: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

        if source.len() != 26
            || !source
                .chars()
                .all(|character| CROCKFORD_BASE32.contains(character))
        {
            return Err(validation_problem(
                ValidationCode::InvalidField,
                "item ID must be a 26-character uppercase Crockford Base32 ULID",
            ));
        }

        source.parse().map(Self).map_err(|_| {
            validation_problem(ValidationCode::InvalidField, "item ID must be a valid ULID")
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemKind {
    Document,
    Ticket,
    Comment,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ValidationCode {
    InvalidPath,
    MissingFrontMatter,
    MalformedFrontMatter,
    MalformedConfiguration,
    MissingField,
    InvalidField,
    KindPathMismatch,
    DuplicateId,
    MissingCommentItem,
    MissingParent,
    CrossItemParent,
    CommentCycle,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidationProblem {
    pub path: PathBuf,
    pub code: ValidationCode,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RepositoryConfig {
    pub primary_branch: String,
    pub publication_remote: Option<String>,
    pub unknown: toml::Table,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Integration {
    Direct,
    PullRequest,
}

impl Integration {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::PullRequest => "pull_request",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgeKind {
    BitbucketCloud,
    BitbucketDataCenter,
    Github,
    Gitlab,
}

impl ForgeKind {
    pub const ALL: [Self; 4] = [
        Self::BitbucketCloud,
        Self::BitbucketDataCenter,
        Self::Github,
        Self::Gitlab,
    ];

    /// The kind a contract spelling names, or `None` for any other text.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::BitbucketCloud => "bitbucket-cloud",
            Self::BitbucketDataCenter => "bitbucket-data-center",
            Self::Github => "github",
            Self::Gitlab => "gitlab",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForgeSetting {
    pub kind: Option<ForgeKind>,
    pub web_url: Option<String>,
    pub pull_request_url: Option<String>,
}

impl RepositoryConfig {
    /// The integration mode: `Direct` when absent, and also when the table
    /// holds an invalid value, which parse and serialize refuse.
    pub fn integration(&self) -> Integration {
        mode_from_table(&self.unknown).unwrap_or(Integration::Direct)
    }

    /// The `[forge]` setting, or `None` when it is absent or invalid.
    pub fn forge(&self) -> Option<ForgeSetting> {
        forge_from_table(&self.unknown).ok().flatten()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub id: ItemId,
    pub title: String,
    pub body: String,
    pub unknown: Mapping,
}

impl Document {
    pub fn set_title(&mut self, title: String) -> Result<(), ValidationProblem> {
        validate_non_empty_item_text(&title, "title")?;
        self.title = title;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ticket {
    pub id: ItemId,
    pub title: String,
    pub ticket_type: String,
    pub status: String,
    pub project: Option<String>,
    pub team: Option<String>,
    pub closed_at: Option<OffsetDateTime>,
    pub closed_by: Option<String>,
    pub body: String,
    pub unknown: Mapping,
}

/// The optional ticket front matter keys that relate one ticket to others
/// and give it a short code. They are not fields of `Ticket`: they stay in
/// `Ticket::unknown`, and `ticket_relationships` reads them from there. The
/// serializer keeps their values as it keeps any key it does not define,
/// except that it writes a `deps` with no problem sorted, and leaves out a
/// `deps` or `parent` that is null and a `deps` that is empty.
pub const RELATIONSHIP_KEYS: [&str; 3] = ["slug", "parent", "deps"];

/// The optional ticket front matter keys that hold a ticket's queue,
/// priority, assignee and worker record. Like the relationship keys they
/// stay in `Ticket::unknown`, and `ticket_fields` reads them from there.
pub const FIELD_KEYS: [&str; 5] = ["queue", "priority", "assignee", "worker", "worker_since"];

/// Why a relationship value was ignored.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelationshipProblemCode {
    /// `deps` is not a sequence, or a `deps` entry or `parent` is not a
    /// string.
    WrongType,
    /// A `deps` entry or `parent` is a string that is not an item ID.
    InvalidId,
    /// A `deps` entry or `parent` names the ticket itself.
    SelfReference,
    /// A `deps` entry repeats an earlier one.
    DuplicateDependency,
    /// `slug` is not a string that follows the short code grammar.
    InvalidSlug,
}

impl RelationshipProblemCode {
    pub const ALL: [Self; 5] = [
        Self::WrongType,
        Self::InvalidId,
        Self::SelfReference,
        Self::DuplicateDependency,
        Self::InvalidSlug,
    ];
}

/// One ignored relationship value. `detail` is the item ID the problem is
/// about, when the value was one; it is never text taken from the file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelationshipProblem {
    pub code: RelationshipProblemCode,
    pub detail: Option<ItemId>,
}

/// A ticket's `slug`, `parent` and `deps`, as far as they are valid.
///
/// `deps` is in the file's order, each ID once. A value that is not valid
/// is left out of its field and listed in `problems`, in the order slug,
/// parent, then each `deps` entry; none of them makes the ticket
/// nonconforming. Whether a target exists, and whether it is a ticket,
/// cannot be known from one file and is not checked here.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TicketRelationships {
    pub slug: Option<String>,
    pub parent: Option<ItemId>,
    pub deps: Vec<ItemId>,
    pub problems: Vec<RelationshipProblem>,
}

/// Reads the relationship keys from `ticket.unknown`, which is left as it
/// is.
///
/// A key whose value is YAML null is read as an absent key. A short code
/// written with uppercase letters is read in lowercase; the file keeps its
/// own spelling.
///
/// A short code must be a YAML string. One a plain scalar would read as
/// another type has to be quoted when it is written: `1e-12345` unquoted is
/// a number, and is reported as an invalid slug.
pub fn ticket_relationships(ticket: &Ticket) -> TicketRelationships {
    let mut view = TicketRelationships::default();
    let mut ignore = |code, detail| view.problems.push(RelationshipProblem { code, detail });
    let value = |key: &str| ticket.unknown.get(key).filter(|value| !value.is_null());

    let slug = value("slug").and_then(|value| {
        let slug = value.as_str().and_then(normalized_slug);
        if slug.is_none() {
            ignore(RelationshipProblemCode::InvalidSlug, None);
        }
        slug
    });
    let parent = value("parent").and_then(|value| match relationship_target(&ticket.id, value) {
        Ok(parent) => Some(parent),
        Err((code, detail)) => {
            ignore(code, detail);
            None
        }
    });
    let mut deps = Vec::new();
    match value("deps") {
        None => {}
        Some(Value::Sequence(entries)) => {
            for entry in entries {
                match relationship_target(&ticket.id, entry) {
                    Ok(dependency) if deps.contains(&dependency) => ignore(
                        RelationshipProblemCode::DuplicateDependency,
                        Some(dependency),
                    ),
                    Ok(dependency) => deps.push(dependency),
                    Err((code, detail)) => ignore(code, detail),
                }
            }
        }
        Some(_) => ignore(RelationshipProblemCode::WrongType, None),
    }

    view.slug = slug;
    view.parent = parent;
    view.deps = deps;
    view
}

/// The other ticket a `parent` value or a `deps` entry names, or why it
/// names none.
fn relationship_target(
    ticket: &ItemId,
    value: &Value,
) -> Result<ItemId, (RelationshipProblemCode, Option<ItemId>)> {
    let text = value
        .as_str()
        .ok_or((RelationshipProblemCode::WrongType, None))?;
    let target: ItemId = text
        .parse()
        .map_err(|_| (RelationshipProblemCode::InvalidId, None))?;
    if target == *ticket {
        return Err((RelationshipProblemCode::SelfReference, Some(target)));
    }
    Ok(target)
}

/// Whether `value` is a short code: an optional prefix of one to eight
/// lowercase letters or digits, initials of two or three, and a code of
/// five to eight lowercase Crockford Base32 characters, joined by hyphens.
///
/// Only the lowercase spelling is one: it is how a short code is stored
/// and displayed. `normalized_slug` gives it for a code written in any
/// case.
pub fn is_valid_slug(value: &str) -> bool {
    const CROCKFORD_BASE32_LOWERCASE: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";

    let alphanumeric = |part: &str, lengths: std::ops::RangeInclusive<usize>| {
        lengths.contains(&part.len())
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    };
    let parts: Vec<&str> = value.split('-').collect();
    let (prefix, initials, code) = match parts.as_slice() {
        [initials, code] => (None, initials, code),
        [prefix, initials, code] => (Some(prefix), initials, code),
        _ => return false,
    };
    prefix.is_none_or(|prefix| alphanumeric(prefix, 1..=8))
        && alphanumeric(initials, 2..=3)
        && (5..=8).contains(&code.len())
        && code
            .bytes()
            .all(|byte| CROCKFORD_BASE32_LOWERCASE.contains(&byte))
}

/// `value` in lowercase when that is a short code, so that a code is
/// matched without regard to the case it was written in. Only ASCII
/// letters change case; everything else about the grammar is as strict as
/// `is_valid_slug`.
pub fn normalized_slug(value: &str) -> Option<String> {
    let slug = value.to_ascii_lowercase();
    is_valid_slug(&slug).then_some(slug)
}

/// The key in `RepositoryConfig::unknown` that holds the short code prefix.
pub const SLUG_PREFIX_KEY: &str = "ticket_slug_prefix";
/// The key in `RepositoryConfig::unknown` that holds the code length.
pub const SLUG_CODE_LENGTH_KEY: &str = "ticket_slug_code_length";
/// The code length when the configuration sets none.
pub const DEFAULT_SLUG_CODE_LENGTH: usize = 5;

/// Why the repository's short code settings cannot be used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SlugSettingsProblem {
    /// `ticket_slug_prefix` is not a string of one to eight lowercase
    /// letters or digits.
    InvalidPrefix,
    /// `ticket_slug_code_length` is not an integer from 5 to 8.
    InvalidCodeLength,
}

/// Why a text is not usable as initials.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InitialsProblem {
    /// Not two or three ASCII letters or digits.
    Invalid,
}

/// The short code for a ticket: the leading `length * 5` bits of the BLAKE3
/// hash of the ULID's 26 ASCII characters, most significant bit first, five
/// bits per character, in the lowercase Crockford alphabet. A longer code
/// begins with every shorter one. `length` is meant to be 5 to 8, as
/// `slug_settings` returns it; the hash supplies at most 51 characters.
pub fn short_code(ulid_text: &str, length: usize) -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";

    let hash = blake3::hash(ulid_text.as_bytes());
    let bytes = hash.as_bytes();
    (0..length.min(bytes.len() * 8 / 5))
        .map(|index| {
            let first = index * 5;
            // Five bits starting at bit `first`, which span at most two bytes.
            let window = u16::from(bytes[first / 8]) << 8
                | bytes.get(first / 8 + 1).copied().map_or(0, u16::from);
            let value = (window >> (11 - first % 8)) & 0x1f;
            char::from(ALPHABET[usize::from(value)])
        })
        .collect()
}

/// Initials from a name: the first character of the first and of the last
/// whitespace-separated word, or the first two characters of a one-word
/// name, lowercased. `None` when that is not two ASCII letters or digits;
/// nothing is transliterated.
pub fn derive_initials(name: &str) -> Option<String> {
    let mut words = name.split_whitespace();
    let first = words.next()?;
    let candidate: String = match words.next_back() {
        Some(last) => [first.chars().next()?, last.chars().next()?]
            .into_iter()
            .collect(),
        None => first.chars().take(2).collect(),
    };
    normalize_initials(&candidate).ok()
}

/// `text` lowercased when it is two or three ASCII letters or digits.
pub fn normalize_initials(text: &str) -> Result<String, InitialsProblem> {
    let valid =
        (2..=3).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_alphanumeric());
    if valid {
        Ok(text.to_ascii_lowercase())
    } else {
        Err(InitialsProblem::Invalid)
    }
}

/// The short code prefix and code length a repository configures. An absent
/// prefix is `None` and an absent length is 5. The values live in the
/// configuration's unknown keys, so a bad one does not stop the
/// configuration from parsing; it is reported here, when a slug is composed.
pub fn slug_settings(
    config: &RepositoryConfig,
) -> Result<(Option<String>, usize), SlugSettingsProblem> {
    let prefix = match config.unknown.get(SLUG_PREFIX_KEY) {
        None => None,
        Some(toml::Value::String(prefix))
            if (1..=8).contains(&prefix.len())
                && prefix
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()) =>
        {
            Some(prefix.clone())
        }
        Some(_) => return Err(SlugSettingsProblem::InvalidPrefix),
    };
    let length = match config.unknown.get(SLUG_CODE_LENGTH_KEY) {
        None => DEFAULT_SLUG_CODE_LENGTH,
        Some(toml::Value::Integer(length @ 5..=8)) => *length as usize,
        Some(_) => return Err(SlugSettingsProblem::InvalidCodeLength),
    };
    Ok((prefix, length))
}

/// Joins the parts of a short code with hyphens. The parts are expected to
/// be valid already; `is_valid_slug` is the check.
pub fn compose_slug(prefix: Option<&str>, initials: &str, code: &str) -> String {
    match prefix {
        Some(prefix) => format!("{prefix}-{initials}-{code}"),
        None => format!("{initials}-{code}"),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comment {
    pub id: ItemId,
    pub item_id: ItemId,
    pub parent_id: Option<ItemId>,
    pub created_at: OffsetDateTime,
    /// The identity that created the comment, as `Name <email>`. Set when
    /// the comment is created and never rewritten; `None` when the file
    /// names nobody.
    pub created_by: Option<String>,
    pub body: String,
    pub unknown: Mapping,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CanonicalItem {
    Document(Document),
    Ticket(Ticket),
    Comment(Comment),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ValidatedContext {
    pub items: Vec<CanonicalItem>,
    pub problems: Vec<ValidationProblem>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CommentThread {
    pub comment: Comment,
    pub replies: Vec<CommentThread>,
}

impl Drop for CommentThread {
    /// Drops the replies without recursion, however long a chain of them
    /// is: the drop glue would use a stack frame for each level.
    fn drop(&mut self) {
        let mut pending = std::mem::take(&mut self.replies);
        while let Some(mut thread) = pending.pop() {
            pending.append(&mut thread.replies);
        }
    }
}

/// How long a reply chain the readers' depth tests build, and the stack
/// they read it on: far too small for a recursion per level.
#[cfg(test)]
pub(crate) const DEEP_CHAIN: usize = 20_000;

/// The ID of the comment at `index` of a reply chain: later comments sort
/// after earlier ones.
#[cfg(test)]
pub(crate) fn reply_chain_id(index: usize) -> ItemId {
    format!("01ARZ3NDEK{index:016}").parse().unwrap()
}

/// The comments of one ticket as a single chain `length` long: each is a
/// reply to the one before, all made at the same moment.
#[cfg(test)]
pub(crate) fn reply_chain_context(length: usize) -> ValidatedContext {
    let item_id: ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAW".parse().unwrap();
    let items = (0..length)
        .map(|index| {
            CanonicalItem::Comment(Comment {
                id: reply_chain_id(index),
                item_id: item_id.clone(),
                parent_id: index.checked_sub(1).map(reply_chain_id),
                created_at: OffsetDateTime::UNIX_EPOCH,
                created_by: None,
                body: String::new(),
                unknown: Mapping::new(),
            })
        })
        .collect();
    ValidatedContext {
        items,
        problems: Vec::new(),
    }
}

/// Runs `test` on a thread whose stack, 256 KiB, a recursion per comment of
/// a chain of `DEEP_CHAIN` would overflow many times over: it aborts the
/// process, as it does outside a test.
#[cfg(test)]
pub(crate) fn on_a_small_stack<T: Send + 'static>(test: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(test)
        .unwrap()
        .join()
        .unwrap()
}

impl CanonicalItem {
    pub fn body(&self) -> &str {
        match self {
            Self::Document(document) => &document.body,
            Self::Ticket(ticket) => &ticket.body,
            Self::Comment(comment) => &comment.body,
        }
    }
}

pub fn parse_item(path: &Path, source: &str) -> Result<CanonicalItem, ValidationProblem> {
    let canonical_path = classify_canonical_path(path)?;
    let (front_matter, body) = split_front_matter(path, source)?;
    let value: Value = serde_yaml::from_str(front_matter).map_err(|error| {
        item_problem(
            path,
            ValidationCode::MalformedFrontMatter,
            format!("invalid YAML: {error}"),
        )
    })?;
    let mut values = value.as_mapping().cloned().ok_or_else(|| {
        item_problem(
            path,
            ValidationCode::MalformedFrontMatter,
            "front matter must be a YAML mapping",
        )
    })?;

    match required_bool(path, &mut values, "manyhands_managed")? {
        true => {}
        false => {
            return Err(item_problem(
                path,
                ValidationCode::InvalidField,
                "manyhands_managed must be true",
            ));
        }
    }
    let kind = required_item_string(path, &mut values, "manyhands_kind")?;
    let item = match kind.as_str() {
        "document" => CanonicalItem::Document(Document {
            id: required_item_id(path, &mut values, "id")?,
            title: required_item_string(path, &mut values, "title")?,
            body: body.to_owned(),
            unknown: values,
        }),
        "ticket" => {
            let closed_at = optional_time(path, &mut values, "closed_at")?;
            let closed_by = optional_item_string(path, &mut values, "closed_by")?;
            if closed_at.is_some() != closed_by.is_some() {
                return Err(item_problem(
                    path,
                    ValidationCode::InvalidField,
                    "closed_at and closed_by must either both be present or both be absent",
                ));
            }
            CanonicalItem::Ticket(Ticket {
                id: required_item_id(path, &mut values, "id")?,
                title: required_item_string(path, &mut values, "title")?,
                ticket_type: required_item_string(path, &mut values, "type")?,
                status: required_item_string(path, &mut values, "status")?,
                project: optional_item_string(path, &mut values, "project")?,
                team: optional_item_string(path, &mut values, "team")?,
                closed_at,
                closed_by,
                body: body.to_owned(),
                unknown: values,
            })
        }
        "comment" => CanonicalItem::Comment(Comment {
            id: required_item_id(path, &mut values, "id")?,
            item_id: required_item_id(path, &mut values, "item_id")?,
            parent_id: optional_item_id(path, &mut values, "parent_id")?,
            created_at: required_time(path, &mut values, "created_at")?,
            created_by: comment_author(&mut values),
            body: body.to_owned(),
            unknown: values,
        }),
        _ => Err(item_problem(
            path,
            ValidationCode::InvalidField,
            "manyhands_kind must be document, ticket, or comment",
        ))?,
    };
    validate_item_path(path, &canonical_path, &item)?;
    Ok(item)
}

/// The front matter of `source` as a mapping, read without asking that the
/// file be a conforming item: what a repair reads of a file that is not
/// one. `None` when there is no front matter between its delimiters, or
/// what is there is not a YAML mapping. No field is validated.
pub(crate) fn front_matter(source: &str) -> Option<Mapping> {
    let (front_matter, _) = split_front_matter(Path::new(""), source).ok()?;
    serde_yaml::from_str::<Value>(front_matter)
        .ok()?
        .as_mapping()
        .cloned()
}

pub fn validate_context(sources: impl IntoIterator<Item = (PathBuf, String)>) -> ValidatedContext {
    let mut problems = Vec::new();
    let mut candidates = Vec::new();
    for (path, source) in sources {
        match parse_item(&path, &source) {
            Ok(item) => candidates.push((path, item)),
            Err(problem) => problems.push(problem),
        }
    }

    let mut ids = BTreeMap::<ItemId, Vec<usize>>::new();
    for (index, (_, item)) in candidates.iter().enumerate() {
        ids.entry(item_id(item).clone()).or_default().push(index);
    }
    let mut duplicates = BTreeSet::new();
    for (id, indexes) in &ids {
        if indexes.len() > 1 {
            duplicates.insert(id.clone());
            for &index in indexes {
                problems.push(item_problem(
                    &candidates[index].0,
                    ValidationCode::DuplicateId,
                    "item ID is duplicated in this context",
                ));
            }
        }
    }

    let documents_and_tickets = candidates
        .iter()
        .filter_map(|(_, item)| match item {
            CanonicalItem::Document(document) => Some(document.id.clone()),
            CanonicalItem::Ticket(ticket) => Some(ticket.id.clone()),
            CanonicalItem::Comment(_) => None,
        })
        .filter(|id| !duplicates.contains(id))
        .collect::<BTreeSet<_>>();
    let comments = candidates
        .iter()
        .enumerate()
        .filter_map(|(index, (path, item))| match item {
            CanonicalItem::Comment(comment) if !duplicates.contains(&comment.id) => {
                Some((index, path, comment))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let comment_indexes = comments
        .iter()
        .map(|(index, _, comment)| (comment.id.clone(), *index))
        .collect::<BTreeMap<_, _>>();
    let comment_items = comments
        .iter()
        .map(|(_, _, comment)| (comment.id.clone(), comment.item_id.clone()))
        .collect::<BTreeMap<_, _>>();
    let mut invalid_comments = HashSet::<ItemId>::new();

    for (_, path, comment) in &comments {
        if !documents_and_tickets.contains(&comment.item_id) {
            invalid_comments.insert(comment.id.clone());
            problems.push(item_problem(
                path,
                ValidationCode::MissingCommentItem,
                "comment item_id does not refer to a document or ticket",
            ));
        }
        if let Some(parent_id) = &comment.parent_id {
            match comment_items.get(parent_id) {
                None => {
                    invalid_comments.insert(comment.id.clone());
                    problems.push(item_problem(
                        path,
                        ValidationCode::MissingParent,
                        "comment parent_id does not refer to a comment",
                    ));
                }
                Some(parent_item_id) if parent_item_id != &comment.item_id => {
                    invalid_comments.insert(comment.id.clone());
                    problems.push(item_problem(
                        path,
                        ValidationCode::CrossItemParent,
                        "comment parent_id belongs to a different item",
                    ));
                }
                Some(_) => {}
            }
        }
    }

    let mut cycle_detector = CommentCycleDetector {
        comment_indexes: &comment_indexes,
        comment_items: &comment_items,
        candidates: &candidates,
        visiting: BTreeMap::new(),
        visited: BTreeSet::new(),
        stack: Vec::new(),
        cycles: BTreeSet::new(),
    };
    for (_, _, comment) in &comments {
        cycle_detector.visit(&comment.id);
    }
    for (_, path, comment) in &comments {
        if cycle_detector.cycles.contains(&comment.id) {
            invalid_comments.insert(comment.id.clone());
            problems.push(item_problem(
                path,
                ValidationCode::CommentCycle,
                "comment parent relationships contain a cycle",
            ));
        }
    }

    // Every reply under an invalid comment is invalid. A breadth-first walk
    // outward from the invalid comments over hashed adjacency visits each
    // comment once, so it takes expected linear time for a chain of any
    // length. The walk records each comment's depth below the invalid ones;
    // problems are then reported by depth, each depth in the order of
    // `comments`, with no comparison sort.
    let positions = comments
        .iter()
        .enumerate()
        .map(|(position, (_, _, comment))| (&comment.id, position))
        .collect::<HashMap<_, _>>();
    let mut replies = vec![Vec::new(); comments.len()];
    for (position, (_, _, comment)) in comments.iter().enumerate() {
        if let Some(parent) = comment
            .parent_id
            .as_ref()
            .and_then(|parent_id| positions.get(parent_id))
        {
            replies[*parent].push(position);
        }
    }
    let mut depths = vec![None::<usize>; comments.len()];
    let mut walk = Vec::new();
    for (position, (_, _, comment)) in comments.iter().enumerate() {
        if invalid_comments.contains(&comment.id) {
            depths[position] = Some(0);
            walk.push(position);
        }
    }
    let mut next = 0;
    let mut deepest = 0;
    while let Some(&position) = walk.get(next) {
        next += 1;
        let depth = depths[position].unwrap_or_default() + 1;
        for &reply in &replies[position] {
            if depths[reply].is_none() {
                depths[reply] = Some(depth);
                deepest = depth;
                walk.push(reply);
            }
        }
    }
    let mut levels = vec![Vec::new(); deepest + 1];
    for (position, depth) in depths.iter().enumerate() {
        if let Some(depth @ 1..) = depth {
            levels[*depth].push(position);
        }
    }
    for position in levels.into_iter().flatten() {
        let (_, path, comment) = &comments[position];
        invalid_comments.insert(comment.id.clone());
        problems.push(item_problem(
            path,
            ValidationCode::MissingParent,
            "comment parent_id refers to a nonconforming or unavailable comment",
        ));
    }

    let items = candidates
        .into_iter()
        .filter_map(|(_, item)| match &item {
            CanonicalItem::Document(document) if !duplicates.contains(&document.id) => Some(item),
            CanonicalItem::Ticket(ticket) if !duplicates.contains(&ticket.id) => Some(item),
            CanonicalItem::Comment(comment)
                if !duplicates.contains(&comment.id) && !invalid_comments.contains(&comment.id) =>
            {
                Some(item)
            }
            _ => None,
        })
        .collect();
    ValidatedContext { items, problems }
}

/// The comment threads of `context`: root comments in `created_at` and then
/// ID order, and the replies to each comment in that order, to any depth.
/// A chain of replies is walked without recursion, however long it is.
pub fn ordered_comment_threads(context: &ValidatedContext) -> Vec<CommentThread> {
    let mut children = BTreeMap::<Option<ItemId>, Vec<Comment>>::new();
    for item in &context.items {
        if let CanonicalItem::Comment(comment) = item {
            children
                .entry(comment.parent_id.clone())
                .or_default()
                .push(comment.clone());
        }
    }
    build_comment_threads(&mut children)
}

fn item_id(item: &CanonicalItem) -> &ItemId {
    match item {
        CanonicalItem::Document(document) => &document.id,
        CanonicalItem::Ticket(ticket) => &ticket.id,
        CanonicalItem::Comment(comment) => &comment.id,
    }
}

struct CommentCycleDetector<'a> {
    comment_indexes: &'a BTreeMap<ItemId, usize>,
    comment_items: &'a BTreeMap<ItemId, ItemId>,
    candidates: &'a [(PathBuf, CanonicalItem)],
    visiting: BTreeMap<ItemId, usize>,
    visited: BTreeSet<ItemId>,
    stack: Vec<ItemId>,
    cycles: BTreeSet<ItemId>,
}

impl CommentCycleDetector<'_> {
    /// Follows the parent chain from `id` until it ends, reaches a comment
    /// already finished, or comes back to one on the way, which is a cycle.
    /// Each comment has one parent, so the walk is a loop, not a recursion:
    /// a chain of any length takes no more stack than a short one.
    fn visit(&mut self, id: &ItemId) {
        let base = self.stack.len();
        let mut next = Some(id.clone());
        while let Some(id) = next.take() {
            if self.visited.contains(&id) {
                break;
            }
            if let Some(&start) = self.visiting.get(&id) {
                self.cycles.extend(self.stack[start..].iter().cloned());
                break;
            }
            let Some(&index) = self.comment_indexes.get(&id) else {
                break;
            };
            let CanonicalItem::Comment(comment) = &self.candidates[index].1 else {
                break;
            };
            next = comment
                .parent_id
                .clone()
                .filter(|parent_id| self.comment_items.get(parent_id) == Some(&comment.item_id));
            self.visiting.insert(id.clone(), self.stack.len());
            self.stack.push(id);
        }
        for id in self.stack.drain(base..) {
            self.visiting.remove(&id);
            self.visited.insert(id);
        }
    }
}

/// The comments whose parent is `parent_id`, in `created_at` and then ID
/// order, taken out of `children`.
fn take_comment_children(
    parent_id: Option<ItemId>,
    children: &mut BTreeMap<Option<ItemId>, Vec<Comment>>,
) -> std::vec::IntoIter<Comment> {
    let mut comments = children.remove(&parent_id).unwrap_or_default();
    comments.sort_by(|left, right| {
        left.created_at
            .cmp(&right.created_at)
            .then_with(|| left.id.cmp(&right.id))
    });
    comments.into_iter()
}

/// A comment whose replies are being built: the replies done, and the
/// comments still to build under it.
struct ThreadInProgress {
    comment: Comment,
    replies: Vec<CommentThread>,
    pending: std::vec::IntoIter<Comment>,
}

/// The threads from the root comments down, depth first, with the comments
/// still to build at each level on a stack of their own, so that no depth
/// of replies uses the call stack. A comment's children are taken out of
/// `children` when it is reached, as they were when this recursed.
fn build_comment_threads(
    children: &mut BTreeMap<Option<ItemId>, Vec<Comment>>,
) -> Vec<CommentThread> {
    let mut roots = Vec::new();
    let mut root_pending = take_comment_children(None, children);
    let mut open: Vec<ThreadInProgress> = Vec::new();
    loop {
        let next = match open.last_mut() {
            Some(top) => top.pending.next(),
            None => root_pending.next(),
        };
        match next {
            Some(comment) => {
                let pending = take_comment_children(Some(comment.id.clone()), children);
                open.push(ThreadInProgress {
                    comment,
                    replies: Vec::new(),
                    pending,
                });
            }
            None => {
                let Some(done) = open.pop() else {
                    return roots;
                };
                let thread = CommentThread {
                    comment: done.comment,
                    replies: done.replies,
                };
                match open.last_mut() {
                    Some(parent) => parent.replies.push(thread),
                    None => roots.push(thread),
                }
            }
        }
    }
}

enum CanonicalPath {
    Document,
    Ticket(ItemId),
    Comment { item_id: ItemId, id: ItemId },
}

fn classify_canonical_path(path: &Path) -> Result<CanonicalPath, ValidationProblem> {
    let text = path.to_str().ok_or_else(|| {
        item_problem(
            path,
            ValidationCode::InvalidPath,
            "path components must be valid UTF-8",
        )
    })?;
    if text.contains('\\') {
        return Err(item_problem(
            path,
            ValidationCode::InvalidPath,
            "path must use forward slashes",
        ));
    }
    if text.is_empty() || has_invalid_raw_path_segments(text) {
        return Err(item_problem(
            path,
            ValidationCode::InvalidPath,
            "path must not be empty or contain empty, . or .. components",
        ));
    }

    let mut components = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(component) => {
                components.push(component.to_str().ok_or_else(|| {
                    item_problem(
                        path,
                        ValidationCode::InvalidPath,
                        "path components must be valid UTF-8",
                    )
                })?)
            }
            Component::CurDir
            | Component::ParentDir
            | Component::RootDir
            | Component::Prefix(_) => {
                return Err(item_problem(
                    path,
                    ValidationCode::InvalidPath,
                    "path must be relative and contain only normal components",
                ));
            }
        }
    }

    if components.starts_with(&[".manyhands", "worktrees"]) {
        return Err(item_problem(
            path,
            ValidationCode::InvalidPath,
            "paths under .manyhands/worktrees are not canonical items",
        ));
    }
    match components.as_slice() {
        ["docs", rest @ ..]
            if !rest.is_empty() && rest.last().is_some_and(|name| name.ends_with(".md")) =>
        {
            Ok(CanonicalPath::Document)
        }
        [".manyhands", "tickets", id, "ticket.md"] => {
            Ok(CanonicalPath::Ticket(path_item_id(path, id)?))
        }
        [".manyhands", "comments", item_id, filename] => {
            let id = filename.strip_suffix(".md").ok_or_else(|| {
                item_problem(
                    path,
                    ValidationCode::InvalidPath,
                    "comment filename must be an item ID followed by .md",
                )
            })?;
            Ok(CanonicalPath::Comment {
                item_id: path_item_id(path, item_id)?,
                id: path_item_id(path, id)?,
            })
        }
        _ => Err(item_problem(
            path,
            ValidationCode::InvalidPath,
            "path is not a canonical document, ticket, or comment location",
        )),
    }
}

/// The kind of item a repository-relative path can hold, by the path alone:
/// `docs/**/*.md`, `.manyhands/tickets/<id>/ticket.md` or
/// `.manyhands/comments/<item id>/<id>.md`. Any other path, and any path
/// that is absolute, empty or has a `.`, `..` or empty component, is
/// `InvalidPath`. Nothing is read.
pub fn item_path_kind(path: &Path) -> Result<ItemKind, ValidationProblem> {
    Ok(match classify_canonical_path(path)? {
        CanonicalPath::Document => ItemKind::Document,
        CanonicalPath::Ticket(_) => ItemKind::Ticket,
        CanonicalPath::Comment { .. } => ItemKind::Comment,
    })
}

fn has_invalid_raw_path_segments(path: &str) -> bool {
    path.split('/')
        .any(|segment| segment.is_empty() || matches!(segment, "." | ".."))
}

fn path_item_id(path: &Path, value: &str) -> Result<ItemId, ValidationProblem> {
    value.parse().map_err(|_| {
        item_problem(
            path,
            ValidationCode::InvalidPath,
            "path item ID must be a canonical ULID",
        )
    })
}

fn validate_item_path(
    path: &Path,
    canonical_path: &CanonicalPath,
    item: &CanonicalItem,
) -> Result<(), ValidationProblem> {
    match (canonical_path, item) {
        (CanonicalPath::Document, CanonicalItem::Document(_)) => Ok(()),
        (CanonicalPath::Ticket(path_id), CanonicalItem::Ticket(ticket))
            if path_id == &ticket.id =>
        {
            Ok(())
        }
        (
            CanonicalPath::Comment {
                item_id: path_item_id,
                id: path_id,
            },
            CanonicalItem::Comment(comment),
        ) if path_item_id == &comment.item_id && path_id == &comment.id => Ok(()),
        (CanonicalPath::Ticket(_), CanonicalItem::Ticket(_))
        | (CanonicalPath::Comment { .. }, CanonicalItem::Comment(_)) => Err(item_problem(
            path,
            ValidationCode::InvalidField,
            "path item ID does not match front matter",
        )),
        _ => Err(item_problem(
            path,
            ValidationCode::KindPathMismatch,
            "item kind does not match its canonical path",
        )),
    }
}

pub fn serialize_item(item: &CanonicalItem) -> Result<String, ValidationProblem> {
    let (mut values, body) = match item {
        CanonicalItem::Document(document) => {
            validate_non_empty_item_text(&document.title, "title")?;
            let mut values = document.unknown.clone();
            insert_known(&mut values, "id", document.id.to_string());
            insert_known(&mut values, "title", document.title.clone());
            (values, &document.body)
        }
        CanonicalItem::Ticket(ticket) => {
            validate_non_empty_item_text(&ticket.title, "title")?;
            validate_non_empty_item_text(&ticket.ticket_type, "type")?;
            validate_non_empty_item_text(&ticket.status, "status")?;
            validate_optional_text(&ticket.project, "project")?;
            validate_optional_text(&ticket.team, "team")?;
            validate_optional_text(&ticket.closed_by, "closed_by")?;
            if ticket.closed_at.is_some() != ticket.closed_by.is_some() {
                return Err(pathless_item_problem(
                    ValidationCode::InvalidField,
                    "closed_at and closed_by must either both be present or both be absent",
                ));
            }
            let mut values = ticket.unknown.clone();
            canonicalize_relationships(&ticket.id, &mut values);
            insert_known(&mut values, "id", ticket.id.to_string());
            insert_known(&mut values, "title", ticket.title.clone());
            insert_known(&mut values, "type", ticket.ticket_type.clone());
            insert_known(&mut values, "status", ticket.status.clone());
            insert_optional_known(&mut values, "project", &ticket.project);
            insert_optional_known(&mut values, "team", &ticket.team);
            remove_known(&mut values, "closed_at");
            if let Some(closed_at) = ticket.closed_at {
                insert_known(&mut values, "closed_at", format_time(closed_at)?);
            }
            insert_optional_known(&mut values, "closed_by", &ticket.closed_by);
            (values, &ticket.body)
        }
        CanonicalItem::Comment(comment) => {
            validate_optional_text(&comment.created_by, "created_by")?;
            let mut values = comment.unknown.clone();
            insert_known(&mut values, "id", comment.id.to_string());
            insert_known(&mut values, "item_id", comment.item_id.to_string());
            remove_known(&mut values, "parent_id");
            if let Some(parent_id) = &comment.parent_id {
                insert_known(&mut values, "parent_id", parent_id.to_string());
            }
            insert_known(&mut values, "created_at", format_time(comment.created_at)?);
            // A value that names nobody is in the unknown keys and stays there.
            if let Some(created_by) = &comment.created_by {
                insert_known(&mut values, "created_by", created_by.clone());
            }
            (values, &comment.body)
        }
    };
    insert_known(&mut values, "manyhands_managed", true);
    let kind = match item {
        CanonicalItem::Document(_) => "document",
        CanonicalItem::Ticket(_) => "ticket",
        CanonicalItem::Comment(_) => "comment",
    };
    insert_known(&mut values, "manyhands_kind", kind);

    let yaml = serde_yaml::to_string(&values).map_err(|error| {
        pathless_item_problem(
            ValidationCode::InvalidField,
            format!("cannot serialize YAML front matter: {error}"),
        )
    })?;
    let yaml = yaml.strip_prefix("---\n").unwrap_or(&yaml);
    Ok(format!("---\n{yaml}---\n{body}"))
}

/// Puts a ticket's `deps` and `parent` in the form they are written in,
/// where `ticket_relationships` reports no problem for them: `deps` sorted
/// by ID text, and a key that holds no relationship, a null or an empty
/// list, left out. A `deps` with a problem, a repeated entry included, is
/// left as it was read, and so is `slug` in every case. The keys that stay
/// keep their places.
fn canonicalize_relationships(ticket: &ItemId, values: &mut Mapping) {
    if values.get("parent").is_some_and(Value::is_null) {
        values.shift_remove("parent");
    }
    let dependencies = match values.get("deps") {
        Some(Value::Null) => Some(Vec::new()),
        Some(Value::Sequence(entries)) => {
            let mut dependencies = Vec::with_capacity(entries.len());
            for entry in entries {
                match relationship_target(ticket, entry) {
                    Ok(dependency) if !dependencies.contains(&dependency) => {
                        dependencies.push(dependency);
                    }
                    _ => return,
                }
            }
            Some(dependencies)
        }
        _ => None,
    };
    let Some(dependencies) = dependencies else {
        return;
    };
    if dependencies.is_empty() {
        values.shift_remove("deps");
        return;
    }
    let mut dependencies: Vec<String> = dependencies.iter().map(ItemId::to_string).collect();
    dependencies.sort();
    // Inserting over a key keeps its place.
    insert_known(
        values,
        "deps",
        Value::Sequence(dependencies.into_iter().map(Value::String).collect()),
    );
}

fn split_front_matter<'a>(
    path: &Path,
    source: &'a str,
) -> Result<(&'a str, &'a str), ValidationProblem> {
    let content_start = if source.starts_with("---\n") {
        4
    } else if source.starts_with("---\r\n") {
        5
    } else {
        return Err(item_problem(
            path,
            ValidationCode::MissingFrontMatter,
            "front matter must begin at byte zero with ---",
        ));
    };
    let mut line_start = content_start;
    while line_start < source.len() {
        let remaining = &source[line_start..];
        let Some(newline) = remaining.find('\n') else {
            if remaining == "---" {
                return Ok((&source[content_start..line_start], ""));
            }
            break;
        };
        let line_end = line_start + newline;
        let line = source[line_start..line_end]
            .strip_suffix('\r')
            .unwrap_or(&source[line_start..line_end]);
        if line == "---" {
            return Ok((&source[content_start..line_start], &source[line_end + 1..]));
        }
        line_start = line_end + 1;
    }
    Err(item_problem(
        path,
        ValidationCode::MalformedFrontMatter,
        "front matter is missing a closing --- delimiter",
    ))
}

fn required_bool(path: &Path, values: &mut Mapping, name: &str) -> Result<bool, ValidationProblem> {
    let value = remove_known(values, name).ok_or_else(|| {
        item_problem(
            path,
            ValidationCode::MissingField,
            format!("missing {name}"),
        )
    })?;
    value.as_bool().ok_or_else(|| {
        item_problem(
            path,
            ValidationCode::InvalidField,
            format!("{name} must be a boolean"),
        )
    })
}

fn required_item_string(
    path: &Path,
    values: &mut Mapping,
    name: &str,
) -> Result<String, ValidationProblem> {
    let value = remove_known(values, name).ok_or_else(|| {
        item_problem(
            path,
            ValidationCode::MissingField,
            format!("missing {name}"),
        )
    })?;
    let value = value.as_str().ok_or_else(|| {
        item_problem(
            path,
            ValidationCode::InvalidField,
            format!("{name} must be a string"),
        )
    })?;
    validate_item_text(path, value, name)?;
    Ok(value.to_owned())
}

fn optional_item_string(
    path: &Path,
    values: &mut Mapping,
    name: &str,
) -> Result<Option<String>, ValidationProblem> {
    let Some(value) = remove_known(values, name) else {
        return Ok(None);
    };
    let value = value.as_str().ok_or_else(|| {
        item_problem(
            path,
            ValidationCode::InvalidField,
            format!("{name} must be a string"),
        )
    })?;
    validate_item_text(path, value, name)?;
    Ok(Some(value.to_owned()))
}

/// Takes a comment's `created_by` when it is what `closed_by` may be, a
/// non-empty string with no NUL. Any other value names nobody: it is left
/// among the unknown keys, and the comment is conforming all the same.
fn comment_author(values: &mut Mapping) -> Option<String> {
    match values.get("created_by") {
        Some(Value::String(author)) if !author.is_empty() && !author.contains('\0') => {
            remove_known(values, "created_by")?
                .as_str()
                .map(str::to_owned)
        }
        _ => None,
    }
}

fn required_item_id(
    path: &Path,
    values: &mut Mapping,
    name: &str,
) -> Result<ItemId, ValidationProblem> {
    let value = required_item_string(path, values, name)?;
    value
        .parse()
        .map_err(|error: ValidationProblem| ValidationProblem {
            path: path.to_owned(),
            ..error
        })
}

fn optional_item_id(
    path: &Path,
    values: &mut Mapping,
    name: &str,
) -> Result<Option<ItemId>, ValidationProblem> {
    let Some(value) = optional_item_string(path, values, name)? else {
        return Ok(None);
    };
    value
        .parse()
        .map(Some)
        .map_err(|error: ValidationProblem| ValidationProblem {
            path: path.to_owned(),
            ..error
        })
}

fn required_time(
    path: &Path,
    values: &mut Mapping,
    name: &str,
) -> Result<OffsetDateTime, ValidationProblem> {
    let value = required_item_string(path, values, name)?;
    parse_time(path, &value, name)
}

fn optional_time(
    path: &Path,
    values: &mut Mapping,
    name: &str,
) -> Result<Option<OffsetDateTime>, ValidationProblem> {
    let Some(value) = optional_item_string(path, values, name)? else {
        return Ok(None);
    };
    parse_time(path, &value, name).map(Some)
}

fn parse_time(path: &Path, value: &str, name: &str) -> Result<OffsetDateTime, ValidationProblem> {
    read_utc_time(value).map_err(|fault| {
        item_problem(
            path,
            ValidationCode::InvalidField,
            match fault {
                TimeFault::NotRfc3339 => format!("{name} must be RFC3339"),
                TimeFault::NotUtc => format!("{name} must use UTC"),
            },
        )
    })
}

/// Why a timestamp is not one a ticket or comment may hold.
enum TimeFault {
    NotRfc3339,
    NotUtc,
}

/// A timestamp as an item holds one: RFC 3339, with offset UTC.
fn read_utc_time(value: &str) -> Result<OffsetDateTime, TimeFault> {
    let time = OffsetDateTime::parse(value, &Rfc3339).map_err(|_| TimeFault::NotRfc3339)?;
    if time.offset() != UtcOffset::UTC {
        return Err(TimeFault::NotUtc);
    }
    Ok(time)
}

/// `read_utc_time` for a reader that only needs to know whether the text is
/// one.
pub(crate) fn utc_time(value: &str) -> Option<OffsetDateTime> {
    read_utc_time(value).ok()
}

fn format_time(value: OffsetDateTime) -> Result<String, ValidationProblem> {
    if value.offset() != UtcOffset::UTC {
        return Err(pathless_item_problem(
            ValidationCode::InvalidField,
            "timestamps must use UTC",
        ));
    }
    value.format(&Rfc3339).map_err(|error| {
        pathless_item_problem(
            ValidationCode::InvalidField,
            format!("cannot serialize timestamp: {error}"),
        )
    })
}

fn validate_item_text(path: &Path, value: &str, name: &str) -> Result<(), ValidationProblem> {
    if value.is_empty() || value.contains('\0') {
        return Err(item_problem(
            path,
            ValidationCode::InvalidField,
            format!("{name} must be non-empty and contain no NUL characters"),
        ));
    }
    Ok(())
}

fn validate_optional_text(value: &Option<String>, name: &str) -> Result<(), ValidationProblem> {
    if let Some(value) = value {
        validate_non_empty_item_text(value, name)?;
    }
    Ok(())
}

/// Shifts the keys after `name` up, so the keys left keep their order.
/// `Mapping::remove` would move the last key into its place.
fn remove_known(values: &mut Mapping, name: &str) -> Option<Value> {
    values.shift_remove(Value::String(name.to_owned()))
}

fn insert_known(values: &mut Mapping, name: &str, value: impl Into<Value>) {
    values.insert(Value::String(name.to_owned()), value.into());
}

fn insert_optional_known(values: &mut Mapping, name: &str, value: &Option<String>) {
    remove_known(values, name);
    if let Some(value) = value {
        insert_known(values, name, value.clone());
    }
}

fn item_problem(
    path: &Path,
    code: ValidationCode,
    message: impl Into<String>,
) -> ValidationProblem {
    ValidationProblem {
        path: path.to_owned(),
        code,
        message: message.into(),
    }
}

fn pathless_item_problem(code: ValidationCode, message: impl Into<String>) -> ValidationProblem {
    ValidationProblem {
        path: PathBuf::new(),
        code,
        message: message.into(),
    }
}

fn validate_non_empty_item_text(value: &str, name: &str) -> Result<(), ValidationProblem> {
    if value.is_empty() || value.contains('\0') {
        return Err(pathless_item_problem(
            ValidationCode::InvalidField,
            format!("{name} must be non-empty and contain no NUL characters"),
        ));
    }
    Ok(())
}

pub fn parse_repository_config(source: &str) -> Result<RepositoryConfig, ValidationProblem> {
    let mut values: toml::Table = source.parse().map_err(|error| {
        validation_problem(
            ValidationCode::MalformedConfiguration,
            format!("invalid TOML configuration: {error}"),
        )
    })?;

    let format_version = values.remove("format_version").ok_or_else(|| {
        validation_problem(ValidationCode::MissingField, "missing format_version")
    })?;
    let format_version = match format_version {
        toml::Value::Integer(version @ (1 | 2)) => version,
        toml::Value::Integer(_) => {
            return Err(validation_problem(
                ValidationCode::InvalidField,
                UNSUPPORTED_FORMAT_VERSION,
            ));
        }
        _ => {
            return Err(validation_problem(
                ValidationCode::InvalidField,
                "format_version must be an integer",
            ));
        }
    };

    let primary_branch = required_string(&mut values, "primary_branch")?;
    let publication_remote = optional_string(&mut values, "publication_remote")?;
    validate_primary_branch_name(&primary_branch)?;
    if let Some(publication_remote) = &publication_remote {
        validate_git_short_name(publication_remote, "publication_remote")?;
    }
    validate_mode_and_forge(format_version, publication_remote.as_deref(), &values)?;

    Ok(RepositoryConfig {
        primary_branch,
        publication_remote,
        unknown: values,
    })
}

pub fn serialize_repository_config(config: &RepositoryConfig) -> Result<String, ValidationProblem> {
    validate_primary_branch_name(&config.primary_branch)?;
    if let Some(publication_remote) = &config.publication_remote {
        validate_git_short_name(publication_remote, "publication_remote")?;
    }
    let format_version = match config.integration() {
        Integration::PullRequest => 2,
        Integration::Direct => 1,
    };
    validate_mode_and_forge(
        format_version,
        config.publication_remote.as_deref(),
        &config.unknown,
    )?;

    let mut values = config.unknown.clone();
    values.remove("format_version");
    values.remove("primary_branch");
    values.remove("publication_remote");
    values.insert(
        "format_version".into(),
        toml::Value::Integer(format_version),
    );
    values.insert(
        "primary_branch".into(),
        toml::Value::String(config.primary_branch.clone()),
    );
    if let Some(publication_remote) = &config.publication_remote {
        values.insert(
            "publication_remote".into(),
            toml::Value::String(publication_remote.clone()),
        );
    }

    toml::to_string(&values).map_err(|error| {
        validation_problem(
            ValidationCode::InvalidField,
            format!("cannot serialize TOML configuration: {error}"),
        )
    })
}

const UNSUPPORTED_FORMAT_VERSION: &str = "unsupported format_version; expected 1 or 2";
const INVALID_INTEGRATION: &str = "integration must be \"direct\" or \"pull_request\"";
const INVALID_FORGE_KIND: &str =
    "forge.kind must be one of bitbucket-cloud, bitbucket-data-center, github, gitlab";

/// The one validation of the mode and the `[forge]` table, shared by parse
/// and serialize. `table` holds every key but the version, the branch and the
/// remote.
fn validate_mode_and_forge(
    format_version: i64,
    publication_remote: Option<&str>,
    table: &toml::Table,
) -> Result<(), ValidationProblem> {
    if !matches!(format_version, 1 | 2) {
        return Err(validation_problem(
            ValidationCode::InvalidField,
            UNSUPPORTED_FORMAT_VERSION,
        ));
    }
    if mode_from_table(table)? == Integration::PullRequest {
        if format_version != 2 {
            return Err(validation_problem(
                ValidationCode::InvalidField,
                "integration = \"pull_request\" requires format_version = 2",
            ));
        }
        if publication_remote.is_none() {
            return Err(validation_problem(
                ValidationCode::InvalidField,
                "integration = \"pull_request\" requires publication_remote",
            ));
        }
    }
    forge_from_table(table)?;
    Ok(())
}

fn mode_from_table(table: &toml::Table) -> Result<Integration, ValidationProblem> {
    match table.get("integration") {
        None => Ok(Integration::Direct),
        Some(toml::Value::String(mode)) if mode == "direct" => Ok(Integration::Direct),
        Some(toml::Value::String(mode)) if mode == "pull_request" => Ok(Integration::PullRequest),
        Some(_) => Err(validation_problem(
            ValidationCode::InvalidField,
            INVALID_INTEGRATION,
        )),
    }
}

fn forge_from_table(table: &toml::Table) -> Result<Option<ForgeSetting>, ValidationProblem> {
    let Some(forge) = table.get("forge") else {
        return Ok(None);
    };
    let toml::Value::Table(forge) = forge else {
        return Err(validation_problem(
            ValidationCode::InvalidField,
            "forge must be a table",
        ));
    };
    if !forge.contains_key("kind") && !forge.contains_key("pull_request_url") {
        return Err(validation_problem(
            ValidationCode::InvalidField,
            "forge needs a kind or a pull_request_url",
        ));
    }
    let kind = match forge.get("kind") {
        None => None,
        Some(toml::Value::String(kind)) => Some(match kind.as_str() {
            "bitbucket-cloud" => ForgeKind::BitbucketCloud,
            "bitbucket-data-center" => ForgeKind::BitbucketDataCenter,
            "github" => ForgeKind::Github,
            "gitlab" => ForgeKind::Gitlab,
            _ => {
                return Err(validation_problem(
                    ValidationCode::InvalidField,
                    INVALID_FORGE_KIND,
                ));
            }
        }),
        Some(_) => {
            return Err(validation_problem(
                ValidationCode::InvalidField,
                INVALID_FORGE_KIND,
            ));
        }
    };
    let web_url = forge_url(forge, "web_url")?;
    let pull_request_url = forge_url(forge, "pull_request_url")?;
    if pull_request_url
        .as_deref()
        .is_some_and(|template| !template.contains("{source}"))
    {
        return Err(validation_problem(
            ValidationCode::InvalidField,
            "forge.pull_request_url must contain {source}",
        ));
    }
    Ok(Some(ForgeSetting {
        kind,
        web_url,
        pull_request_url,
    }))
}

fn forge_url(forge: &toml::Table, key: &str) -> Result<Option<String>, ValidationProblem> {
    let Some(value) = forge.get(key) else {
        return Ok(None);
    };
    match value {
        toml::Value::String(url) if is_absolute_http_url(url) => Ok(Some(url.clone())),
        _ => Err(validation_problem(
            ValidationCode::InvalidField,
            format!("forge.{key} must be an absolute http or https URL"),
        )),
    }
}

fn is_absolute_http_url(value: &str) -> bool {
    let Some(rest) = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !authority.is_empty()
        && !value
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
}

fn required_string(values: &mut toml::Table, name: &str) -> Result<String, ValidationProblem> {
    let value = values.remove(name).ok_or_else(|| {
        validation_problem(ValidationCode::MissingField, format!("missing {name}"))
    })?;
    let value = value.as_str().ok_or_else(|| {
        validation_problem(
            ValidationCode::InvalidField,
            format!("{name} must be a string"),
        )
    })?;
    validate_non_empty_text(value, name)?;
    Ok(value.to_owned())
}

fn optional_string(
    values: &mut toml::Table,
    name: &str,
) -> Result<Option<String>, ValidationProblem> {
    let Some(value) = values.remove(name) else {
        return Ok(None);
    };
    let value = value.as_str().ok_or_else(|| {
        validation_problem(
            ValidationCode::InvalidField,
            format!("{name} must be a string"),
        )
    })?;
    validate_non_empty_text(value, name)?;
    Ok(Some(value.to_owned()))
}

fn validate_non_empty_text(value: &str, name: &str) -> Result<(), ValidationProblem> {
    if value.is_empty() || value.contains('\0') {
        return Err(validation_problem(
            ValidationCode::InvalidField,
            format!("{name} must be non-empty and contain no NUL characters"),
        ));
    }
    Ok(())
}

fn validate_git_short_name(value: &str, name: &str) -> Result<(), ValidationProblem> {
    if !is_valid_git_short_name(value) {
        return Err(validation_problem(
            ValidationCode::InvalidField,
            format!("{name} must be a syntactically valid Git name"),
        ));
    }
    Ok(())
}

fn validate_primary_branch_name(value: &str) -> Result<(), ValidationProblem> {
    validate_git_short_name(value, "primary_branch")?;
    if value == "HEAD" {
        return Err(validation_problem(
            ValidationCode::InvalidField,
            "primary_branch must not be the reserved Git reference HEAD",
        ));
    }
    Ok(())
}

fn is_valid_git_short_name(value: &str) -> bool {
    !value.is_empty()
        && !value.starts_with(['-', '.'])
        && !value.ends_with(['.', '/'])
        && value != "@"
        && !value.contains("..")
        && !value.contains("@{")
        && !value
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
        && !value.contains(['~', '^', ':', '?', '*', '[', '\\'])
        && value.split('/').all(|component| {
            !component.is_empty() && !component.starts_with('.') && !component.ends_with(".lock")
        })
}

fn validation_problem(code: ValidationCode, message: impl Into<String>) -> ValidationProblem {
    ValidationProblem {
        path: PathBuf::from(CONFIG_PATH),
        code,
        message: message.into(),
    }
}
