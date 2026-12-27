//! Read-once mutation input. Values never implement diagnostic formatting.

use std::{collections::BTreeMap, fmt, fs, io::Read, path::Path};

use serde::{
    Deserialize, Deserializer,
    de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor},
};

use manyhands::canonical::{
    is_valid_priority,
    metadata::{
        MetadataChange, MetadataKind, MetadataPatch, MetadataProblem, MetadataRefusal, MetadataVerb,
    },
};
use manyhands::factory::MetadataValue;
use manyhands::repository::RelationshipWrite;

use super::render;

pub struct InputObject {
    fields: BTreeMap<String, Json>,
}

pub enum Tristate {
    Missing,
    Null,
    Value(String),
}

pub enum ListChange {
    Missing,
    Null,
    Value(Vec<String>),
}

pub enum InputError {
    Unreadable,
    NotUtf8,
    Empty,
    Malformed,
    NotObject,
    DuplicateKey(String),
    UnknownField(String),
    Missing(&'static str),
    WrongType {
        field: &'static str,
        expected: &'static str,
    },
    InvalidValue {
        field: &'static str,
        allowed: &'static [&'static str],
    },
    /// A string that is not in the form its field takes, such as a `queue`
    /// that is empty. Names the field and the form, never the value.
    InvalidForm {
        field: &'static str,
        form: &'static str,
    },
    /// A `metadata` member the library's check refuses: the key, never the
    /// value, and why.
    Metadata {
        key: String,
        reason: &'static str,
    },
}

impl InputError {
    pub fn detail(&self) -> String {
        match self {
            Self::Unreadable => "The input could not be read.".into(),
            Self::NotUtf8 => "The input is not UTF-8.".into(),
            Self::Empty => "The input is empty.".into(),
            Self::Malformed => "The input must be exactly one valid JSON object.".into(),
            Self::NotObject => "The input must be a JSON object.".into(),
            Self::DuplicateKey(key) => format!("Duplicate input field: {}.", render::field(key)),
            Self::UnknownField(key) => format!("Unknown input field: {}.", render::field(key)),
            Self::Missing(field) => {
                format!("Required input field is missing: {}.", render::field(field))
            }
            Self::WrongType { field, expected } => format!(
                "Input field {} must be {}.",
                render::field(field),
                render::field(expected)
            ),
            Self::InvalidValue { field, allowed } => format!(
                "Input field {} must be one of: {}.",
                render::field(field),
                allowed
                    .iter()
                    .map(|value| render::field(value))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::InvalidForm { field, form } => {
                format!(
                    "Input field {} must be {}.",
                    render::field(field),
                    render::field(form)
                )
            }
            Self::Metadata { key, reason } => format!(
                "Input field {} is refused: {reason}.",
                render::field(&format!("metadata.{key}"))
            ),
        }
    }
}

impl InputError {
    /// The refusal of a `metadata` entry. An associated function, not a
    /// `From` impl, which would leave `?` over a closure's error ambiguous.
    fn metadata(problem: MetadataProblem) -> Self {
        let reason = match problem.refusal {
            MetadataRefusal::InvalidKey => {
                "a key must not be empty or hold a control character or ="
            }
            MetadataRefusal::OwnedKey => "Manyhands owns this key",
            MetadataRefusal::RepeatedKey => "the key is named twice",
            MetadataRefusal::RemoveOnCreate => "a create cannot remove a key",
            MetadataRefusal::NullSet => "a null value removes the key",
            MetadataRefusal::TooDeep => "the value is nested too deeply",
            MetadataRefusal::DoesNotReadBack => "the value does not read back as written",
        };
        Self::Metadata {
            key: problem.key,
            reason,
        }
    }
}

pub fn read(source: &str, cwd: &Path, stdin: &mut dyn Read) -> Result<InputObject, InputError> {
    let bytes = if source == "-" {
        let mut bytes = Vec::new();
        stdin
            .read_to_end(&mut bytes)
            .map_err(|_| InputError::Unreadable)?;
        bytes
    } else {
        fs::read(cwd.join(source)).map_err(|_| InputError::Unreadable)?
    };
    parse(&bytes)
}

pub fn parse(bytes: &[u8]) -> Result<InputObject, InputError> {
    let text = std::str::from_utf8(bytes).map_err(|_| InputError::NotUtf8)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text
        .bytes()
        .all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n'))
    {
        return Err(InputError::Empty);
    }
    // Keep serde_json's default recursion limit. The seed carries only a duplicate
    // key out of the visitor: no parsing or forwarding of serde's error text.
    let mut duplicate = None;
    let mut deserializer = serde_json::Deserializer::from_str(text);
    let value = JsonSeed {
        duplicate: &mut duplicate,
    }
    .deserialize(&mut deserializer)
    .map_err(|_| duplicate.map_or(InputError::Malformed, InputError::DuplicateKey))?;
    deserializer.end().map_err(|_| InputError::Malformed)?;
    match value {
        Json::Object(fields) => Ok(InputObject { fields }),
        _ => Err(InputError::NotObject),
    }
}

impl InputObject {
    pub fn only(&self, allowed: &[&str]) -> Result<(), InputError> {
        for key in self.fields.keys() {
            if !allowed.contains(&key.as_str()) {
                return Err(InputError::UnknownField(key.clone()));
            }
        }
        Ok(())
    }

    pub fn string(&self, field: &'static str) -> Result<String, InputError> {
        self.optional_string(field)?
            .ok_or(InputError::Missing(field))
    }

    pub fn optional_string(&self, field: &'static str) -> Result<Option<String>, InputError> {
        match self.fields.get(field) {
            None => Ok(None),
            Some(Json::String(value)) => Ok(Some(value.clone())),
            _ => Err(InputError::WrongType {
                field,
                expected: "a string",
            }),
        }
    }

    pub fn nullable_string(&self, field: &'static str) -> Result<Option<String>, InputError> {
        match self.tristate(field)? {
            Tristate::Missing => Err(InputError::Missing(field)),
            Tristate::Null => Ok(None),
            Tristate::Value(value) => Ok(Some(value)),
        }
    }

    pub fn tristate(&self, field: &'static str) -> Result<Tristate, InputError> {
        match self.fields.get(field) {
            None => Ok(Tristate::Missing),
            Some(Json::Null) => Ok(Tristate::Null),
            Some(Json::String(value)) => Ok(Tristate::Value(value.clone())),
            _ => Err(InputError::WrongType {
                field,
                expected: "a string or null",
            }),
        }
    }

    pub fn optional_string_list(
        &self,
        field: &'static str,
    ) -> Result<Option<Vec<String>>, InputError> {
        let wrong_type = || InputError::WrongType {
            field,
            expected: "an array of strings",
        };
        match self.fields.get(field) {
            None => Ok(None),
            Some(Json::Array(values)) => values
                .iter()
                .map(|value| match value {
                    Json::String(value) => Ok(value.clone()),
                    _ => Err(wrong_type()),
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
            _ => Err(wrong_type()),
        }
    }

    pub fn tristate_list(&self, field: &'static str) -> Result<ListChange, InputError> {
        if matches!(self.fields.get(field), Some(Json::Null)) {
            return Ok(ListChange::Null);
        }
        self.optional_string_list(field)
            .map(|values| values.map_or(ListChange::Missing, ListChange::Value))
    }

    /// A required whole number that is not negative.
    pub fn whole_number(&self, field: &'static str) -> Result<u64, InputError> {
        match self.fields.get(field) {
            None => Err(InputError::Missing(field)),
            Some(Json::Number(number)) => number.as_u64().ok_or(InputError::WrongType {
                field,
                expected: "a whole number",
            }),
            Some(_) => Err(InputError::WrongType {
                field,
                expected: "a whole number",
            }),
        }
    }

    /// An optional priority: a JSON number that reads as a whole number from
    /// 0 to `PRIORITY_MAX`. `null` is a type error, as for any optional field.
    pub fn optional_priority(&self, field: &'static str) -> Result<Option<u32>, InputError> {
        match self.fields.get(field) {
            None => Ok(None),
            Some(Json::Number(number)) => number
                .as_u64()
                .filter(|value| is_valid_priority(*value))
                .and_then(|value| u32::try_from(value).ok())
                .map(Some)
                .ok_or(InputError::WrongType {
                    field,
                    expected: PRIORITY_TYPE,
                }),
            Some(_) => Err(InputError::WrongType {
                field,
                expected: PRIORITY_TYPE,
            }),
        }
    }

    /// A priority a save patches: a missing field leaves it, `null` removes
    /// it and a number sets it.
    pub fn tristate_priority(
        &self,
        field: &'static str,
    ) -> Result<RelationshipWrite<u32>, InputError> {
        if matches!(self.fields.get(field), Some(Json::Null)) {
            return Ok(RelationshipWrite::Clear);
        }
        Ok(self
            .optional_priority(field)?
            .map_or(RelationshipWrite::Unchanged, RelationshipWrite::Set))
    }

    pub fn optional_object(&self, field: &'static str) -> Result<Option<InputObject>, InputError> {
        match self.fields.get(field) {
            None => Ok(None),
            Some(Json::Object(fields)) => Ok(Some(InputObject {
                fields: fields.clone(),
            })),
            _ => Err(InputError::WrongType {
                field,
                expected: "an object",
            }),
        }
    }

    /// The optional `metadata` object as a patch, one entry per member in
    /// key order: a value sets the key and `null` removes it. Absent and `{}`
    /// are both the empty patch; anything but an object, `null` included,
    /// is `WrongType`. The library's own check runs here, so that a refused
    /// key is named in human output before anything is read or written.
    pub fn metadata(
        &self,
        kind: MetadataKind,
        verb: MetadataVerb,
    ) -> Result<MetadataPatch, InputError> {
        let patch = match self.fields.get("metadata") {
            None => return Ok(MetadataPatch::default()),
            Some(Json::Object(members)) => MetadataPatch {
                entries: members
                    .iter()
                    .map(|(key, value)| {
                        let change = match value {
                            Json::Null => MetadataChange::Remove,
                            value => MetadataChange::Set(value.to_value()),
                        };
                        (key.clone(), change)
                    })
                    .collect(),
            },
            Some(_) => {
                return Err(InputError::WrongType {
                    field: "metadata",
                    expected: "an object",
                });
            }
        };
        patch.check(kind, verb).map_err(InputError::metadata)?;
        Ok(patch)
    }

    /// An optional object that may be null: the outer `None` is a field that
    /// is absent, `Some(None)` is one that is null.
    pub fn nullable_object(
        &self,
        field: &'static str,
    ) -> Result<Option<Option<InputObject>>, InputError> {
        match self.fields.get(field) {
            None => Ok(None),
            Some(Json::Null) => Ok(Some(None)),
            Some(Json::Object(fields)) => Ok(Some(Some(InputObject {
                fields: fields.clone(),
            }))),
            _ => Err(InputError::WrongType {
                field,
                expected: "an object or null",
            }),
        }
    }

    /// A required, non-empty array of objects. A missing field is
    /// `Missing`; a value that is no array, an element that is no object
    /// and an empty array are each `WrongType`, which names the field and
    /// never a value.
    pub fn object_list(&self, field: &'static str) -> Result<Vec<InputObject>, InputError> {
        let wrong_type = || InputError::WrongType {
            field,
            expected: "a non-empty array of objects",
        };
        match self.fields.get(field) {
            None => Err(InputError::Missing(field)),
            Some(Json::Array(values)) if !values.is_empty() => values
                .iter()
                .map(|value| match value {
                    Json::Object(fields) => Ok(InputObject {
                        fields: fields.clone(),
                    }),
                    _ => Err(wrong_type()),
                })
                .collect(),
            _ => Err(wrong_type()),
        }
    }

    /// An optional array of objects, which may be empty. A value that is no
    /// array and an element that is no object are each `WrongType`, which
    /// names the field and never a value.
    pub fn optional_object_array(
        &self,
        field: &'static str,
    ) -> Result<Option<Vec<InputObject>>, InputError> {
        let wrong_type = || InputError::WrongType {
            field,
            expected: "an array of objects",
        };
        match self.fields.get(field) {
            None => Ok(None),
            Some(Json::Array(values)) => values
                .iter()
                .map(|value| match value {
                    Json::Object(fields) => Ok(InputObject {
                        fields: fields.clone(),
                    }),
                    _ => Err(wrong_type()),
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
            Some(_) => Err(wrong_type()),
        }
    }

    pub fn optional_bool(&self, field: &'static str) -> Result<Option<bool>, InputError> {
        match self.fields.get(field) {
            None => Ok(None),
            Some(Json::Bool(value)) => Ok(Some(*value)),
            Some(_) => Err(InputError::WrongType {
                field,
                expected: "a boolean",
            }),
        }
    }

    /// An optional array of whole numbers, which may be negative: the
    /// library judges the range.
    pub fn optional_integer_list(
        &self,
        field: &'static str,
    ) -> Result<Option<Vec<i64>>, InputError> {
        let wrong_type = || InputError::WrongType {
            field,
            expected: "an array of whole numbers",
        };
        match self.fields.get(field) {
            None => Ok(None),
            Some(Json::Array(values)) => values
                .iter()
                .map(|value| match value {
                    Json::Number(number) => number.as_i64().ok_or_else(wrong_type),
                    _ => Err(wrong_type()),
                })
                .collect::<Result<Vec<_>, _>>()
                .map(Some),
            Some(_) => Err(wrong_type()),
        }
    }

    /// A required value that is a string, a whole number or a boolean.
    pub fn scalar(&self, field: &'static str) -> Result<MetadataValue, InputError> {
        match self.fields.get(field) {
            None => Err(InputError::Missing(field)),
            Some(Json::String(value)) => Ok(MetadataValue::Text(value.clone())),
            Some(Json::Number(number)) => {
                number
                    .as_i64()
                    .map(MetadataValue::Integer)
                    .ok_or(InputError::WrongType {
                        field,
                        expected: "a string, a whole number or a boolean",
                    })
            }
            Some(Json::Bool(value)) => Ok(MetadataValue::Boolean(*value)),
            Some(_) => Err(InputError::WrongType {
                field,
                expected: "a string, a whole number or a boolean",
            }),
        }
    }

    pub fn one_of(
        &self,
        field: &'static str,
        allowed: &'static [&'static str],
    ) -> Result<&'static str, InputError> {
        let value = self.string(field)?;
        allowed
            .iter()
            .copied()
            .find(|allowed| *allowed == value)
            .ok_or(InputError::InvalidValue { field, allowed })
    }
}

const PRIORITY_TYPE: &str = "a whole number from 0 to 2147483647";

#[cfg_attr(not(test), allow(dead_code))]
pub fn schema_name(resource: &str, verb: &str) -> String {
    format!("{resource}_{}.schema.json", verb.replace('-', "_"))
}

/// Retain the entire JSON tree, including types current accessors only refuse.
#[derive(Clone)]
enum Json {
    Null,
    Bool(bool),
    Number(serde_json::Number),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    fn to_value(&self) -> serde_json::Value {
        match self {
            Self::Null => serde_json::Value::Null,
            Self::Bool(value) => serde_json::Value::Bool(*value),
            Self::Number(value) => serde_json::Value::Number(value.clone()),
            Self::String(value) => serde_json::Value::String(value.clone()),
            Self::Array(values) => values.iter().map(Self::to_value).collect(),
            Self::Object(members) => serde_json::Value::Object(
                members
                    .iter()
                    .map(|(key, value)| (key.clone(), value.to_value()))
                    .collect(),
            ),
        }
    }
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        JsonSeed {
            duplicate: &mut None,
        }
        .deserialize(deserializer)
    }
}

struct JsonSeed<'a> {
    duplicate: &'a mut Option<String>,
}

impl<'de> DeserializeSeed<'de> for JsonSeed<'_> {
    type Value = Json;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Json, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for JsonSeed<'_> {
    type Value = Json;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_unit<E: de::Error>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }
    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Json, E> {
        Ok(Json::Bool(value))
    }
    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Json, E> {
        Ok(Json::Number(value.into()))
    }
    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Json, E> {
        Ok(Json::Number(value.into()))
    }
    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Json, E> {
        serde_json::Number::from_f64(value)
            .map(Json::Number)
            .ok_or_else(|| E::custom("invalid JSON number"))
    }
    fn visit_str<E: de::Error>(self, value: &str) -> Result<Json, E> {
        Ok(Json::String(value.to_owned()))
    }
    fn visit_string<E: de::Error>(self, value: String) -> Result<Json, E> {
        Ok(Json::String(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Json, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = sequence.next_element_seed(JsonSeed {
            duplicate: self.duplicate,
        })? {
            values.push(value);
        }
        Ok(Json::Array(values))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        let mut fields = BTreeMap::new();
        while let Some(key) = map.next_key::<String>()? {
            if fields.contains_key(&key) {
                *self.duplicate = Some(key);
                return Err(de::Error::custom("duplicate JSON key"));
            }
            let value = map.next_value_seed(JsonSeed {
                duplicate: self.duplicate,
            })?;
            fields.insert(key, value);
        }
        Ok(Json::Object(fields))
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;
