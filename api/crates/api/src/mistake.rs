//! Reads a refused request again, to say what is wrong with it.
//!
//! serde's own texts quote what was sent, and that can be a pin or a postcode. The error here has room for our own
//! names only: serde hands those over as `&'static str`, and nothing in a request is that.

use crate::problem::Problem;
use serde::{
    Deserializer,
    de::{
        self, DeserializeOwned, IntoDeserializer, Visitor,
        value::{MapDeserializer, SeqDeserializer},
    },
    forward_to_deserialize_any,
};
use serde_json::Value;
use std::fmt;

/// Adds the first thing that is wrong with `sent` as a `T` to `problem`, when it has a name of ours.
pub(crate) fn explain<T: DeserializeOwned>(problem: Problem, sent: Value) -> Problem {
    match T::deserialize(Sent(sent)) {
        Err(Mistake::Missing(name)) => problem.fix(&format!("`{name}` is missing")),
        Err(Mistake::Unknown { what, known }) => {
            let known = known.join("`, `");
            problem.fix(&format!("there is an unknown {what}; the {what}s here are `{known}`"))
        }
        Err(Mistake::Other) | Ok(_) => problem,
    }
}

#[derive(Debug)]
enum Mistake {
    Missing(&'static str),
    Unknown { what: &'static str, known: &'static [&'static str] },
    Other,
}

impl fmt::Display for Mistake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not what the type asks for")
    }
}

impl std::error::Error for Mistake {}

impl de::Error for Mistake {
    fn custom<T: fmt::Display>(_: T) -> Self {
        Self::Other
    }

    fn missing_field(name: &'static str) -> Self {
        Self::Missing(name)
    }

    fn unknown_field(_: &str, known: &'static [&'static str]) -> Self {
        Self::Unknown { what: "field", known }
    }

    fn unknown_variant(_: &str, known: &'static [&'static str]) -> Self {
        Self::Unknown { what: "value", known }
    }
}

/// JSON that is read with [`Mistake`] for an error.
struct Sent(Value);

impl<'de> IntoDeserializer<'de, Mistake> for Sent {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> Deserializer<'de> for Sent {
    type Error = Mistake;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Mistake> {
        match self.0 {
            Value::Object(fields) => {
                let fields = fields.into_iter().map(|(name, value)| (name, Self(value)));
                visitor.visit_map(MapDeserializer::new(fields))
            }
            Value::Array(items) => visitor.visit_seq(SeqDeserializer::new(items.into_iter().map(Self))),
            // Nothing in here has a field.
            simple => simple.deserialize_any(visitor).map_err(|_| Mistake::Other),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Mistake> {
        if self.0.is_null() { visitor.visit_none() } else { visitor.visit_some(self) }
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _: &'static str,
        _: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Mistake> {
        match self.0 {
            Value::String(word) => visitor.visit_enum(word.into_deserializer()),
            _ => Err(Mistake::Other),
        }
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit unit_struct
        newtype_struct seq tuple tuple_struct map struct identifier ignored_any
    }
}
