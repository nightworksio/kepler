//! JSON Pointers (RFC 6901): where in a shape, or in a vendor's published
//! document, a drift or a change is.

use std::borrow::Cow;
use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A JSON Pointer, e.g. `/data/0/status`, or the empty text for the whole
/// document.
///
/// It is empty or starts with `/`, and a `~` in it is always followed by
/// `0` (for `~`) or `1` (for `/`). A pointer into a shape names the node
/// the way the observed JSON names it: an array element is written by its
/// index in the exchange it was seen in, or `0` when the drift is about the
/// merged items node.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JsonPointer(String);

impl JsonPointer {
    /// The pattern of a pointer's schema.
    pub const PATTERN: &'static str = "^(/([^~]|~[01])*)*$";

    /// The pointer to the whole document: the empty text.
    #[must_use]
    pub const fn root() -> Self {
        Self(String::new())
    }

    /// A pointer, checked.
    ///
    /// # Errors
    ///
    /// [`InvalidPointer`] when the text is not empty and does not start
    /// with `/`, or holds a `~` not followed by `0` or `1`.
    pub fn new(text: impl Into<String>) -> Result<Self, InvalidPointer> {
        let text = text.into();
        if !text.is_empty() && !text.starts_with('/') {
            return Err(InvalidPointer {
                text,
                why: "a pointer is empty or starts with `/`",
            });
        }
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '~' && !matches!(chars.next(), Some('0' | '1')) {
                return Err(InvalidPointer {
                    text,
                    why: "a `~` is written `~0`, and a `/` inside a token `~1`",
                });
            }
        }
        Ok(Self(text))
    }

    /// This pointer, one token deeper: `token` is a property name or an
    /// array index, written as it is, and escaped here.
    #[must_use]
    pub fn child(&self, token: &str) -> Self {
        let escaped = token.replace('~', "~0").replace('/', "~1");
        Self(format!("{}/{escaped}", self.0))
    }

    /// The pointer, as it is written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The tokens of the pointer, unescaped, from the outermost.
    pub fn tokens(&self) -> impl Iterator<Item = String> + '_ {
        self.0
            .split('/')
            .skip(1)
            .map(|token| token.replace("~1", "/").replace("~0", "~"))
    }
}

/// A text that is not a JSON Pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidPointer {
    text: String,
    why: &'static str,
}

impl InvalidPointer {
    /// The text that was refused.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Which rule it breaks.
    #[must_use]
    pub fn why(&self) -> &'static str {
        self.why
    }
}

impl fmt::Display for InvalidPointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a JSON Pointer: {}", self.text, self.why)
    }
}

impl Error for InvalidPointer {}

impl fmt::Display for JsonPointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for JsonPointer {
    type Err = InvalidPointer;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::new(text)
    }
}

impl Serialize for JsonPointer {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for JsonPointer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::new(text).map_err(D::Error::custom)
    }
}

impl JsonSchema for JsonPointer {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("JsonPointer")
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A JSON Pointer (RFC 6901); empty for the whole document.",
            "type": "string",
            "pattern": Self::PATTERN,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_escapes_its_token() {
        let pointer = JsonPointer::root().child("data").child("a/b~c").child("0");
        assert_eq!(pointer.as_str(), "/data/a~1b~0c/0");
        assert_eq!(pointer.tokens().collect::<Vec<_>>(), ["data", "a/b~c", "0"]);
        assert_eq!(JsonPointer::new(pointer.as_str()).unwrap(), pointer);
        assert_eq!(JsonPointer::root().tokens().count(), 0);
    }

    #[test]
    fn an_escape_is_undone_in_order() {
        // `~01` is `~1` written escaped, not `/`.
        let pointer = JsonPointer::new("/~01").unwrap();
        assert_eq!(pointer.tokens().collect::<Vec<_>>(), ["~1"]);
    }

    #[test]
    fn a_malformed_pointer_is_refused() {
        for bad in ["data", "/a~", "/a~2", "~0"] {
            assert!(JsonPointer::new(bad).is_err(), "{bad:?} was accepted");
            assert!(serde_json::from_value::<JsonPointer>(bad.into()).is_err());
        }
        for good in ["", "/", "/a", "/a~0~1b", "//"] {
            assert!(JsonPointer::new(good).is_ok(), "{good:?} was refused");
        }
    }
}
