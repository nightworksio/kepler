//! What inference is told about an endpoint.

use std::collections::BTreeSet;

use lunarlight_redact::Redactor;

use crate::keys::is_field_name;

/// What inference needs beyond the bodies: which fields the configuration
/// marks enum-like, and the redactor their values go through.
///
/// Sketches are merged only when they were observed with the same options;
/// the merge does not check it.
#[derive(Debug, Clone)]
pub struct Options {
    enum_like: BTreeSet<String>,
    redactor: Redactor,
}

impl Options {
    /// Options with no enum-like field, redacting with `redactor`.
    #[must_use]
    pub fn new(redactor: Redactor) -> Self {
        Self {
            enum_like: BTreeSet::new(),
            redactor,
        }
    }

    /// Marks the fields named `names` enum-like, as `enum_like` of
    /// `[[vendor.endpoint]]` does (SPEC 3.3).
    ///
    /// A name is a property's name, matched exactly, at any depth: `status`
    /// marks the `status` of the body, of `data`, and of every item of
    /// `lines`. When the field's value is an array, its items are what is
    /// enum-like.
    #[must_use]
    pub fn enum_like<I, S>(mut self, names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.enum_like.extend(names.into_iter().map(Into::into));
        self
    }

    /// `name`, when the configuration marks a property of that name
    /// enum-like.
    pub(crate) fn enum_key<'a>(&self, name: &'a str) -> Option<&'a str> {
        self.enum_like.contains(name).then_some(name)
    }

    /// The redactor an enum-like field's values go through.
    pub(crate) const fn redactor(&self) -> &Redactor {
        &self.redactor
    }

    /// Whether `key` is kept as a property's name ([`is_field_name`]).
    pub(crate) fn field_name(&self, key: &str) -> bool {
        is_field_name(key, &self.redactor)
    }
}
