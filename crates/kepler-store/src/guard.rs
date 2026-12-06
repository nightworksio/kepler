//! The last check before the disk, and the scrubbing of the free text a run
//! record holds (AGENTS.md rule 1).
//!
//! A cassette is scrubbed and gated before the store is handed it
//! ([`Scrubbed`](crate::Scrubbed)). Every other file holds what Kepler
//! derived: shapes, findings, cursors, documents, templates and run
//! records. Each of them is looked through for every secret the run knows,
//! as text and as the strings of its JSON, before a byte is written, and a
//! file that holds one is refused whole. Refused, not rewritten: a shape or
//! a cursor with a value cut out of it is a wrong file, and the secret got
//! there through a fault that has to be found.

use std::borrow::Cow;

use lunarlight_redact::{Keys, Redactor, RuleError};
use lunarlight_secret::Secret;
use serde_json::Value;

/// What the store checks and scrubs with.
#[derive(Debug, Clone)]
pub(crate) struct Guard {
    /// Finds the secrets the run knows, by value alone; nothing where it
    /// knows none.
    known: Option<Redactor>,
    /// Every rule `lunarlight-redact` ships, and the secrets the run knows:
    /// for an error message, which is free text.
    messages: Redactor,
}

impl Guard {
    /// A guard for `secrets`. A blank one is left out, as it is in every
    /// text.
    pub(crate) fn new(secrets: Vec<Secret<String>>) -> Result<Self, RuleError> {
        let secrets: Vec<Secret<String>> = secrets
            .into_iter()
            .filter(|secret| !secret.expose().trim().is_empty())
            .collect();
        let known = if secrets.is_empty() {
            None
        } else {
            Some(
                Redactor::builder()
                    .keys(Keys::none())
                    .shapes(Vec::new())
                    .known(secrets.clone())
                    .build()?,
            )
        };
        let messages = Redactor::builder().known(secrets).build()?;
        Ok(Self { known, messages })
    }

    /// Whether `text` holds a secret the run knows.
    pub(crate) fn finds(&self, text: &str) -> bool {
        self.known
            .as_ref()
            .is_some_and(|known| matches!(known.text(text), Cow::Owned(_)))
    }

    /// Whether a string or a key of `value` holds a secret the run knows:
    /// for one that JSON escapes, which its text does not show as it is.
    pub(crate) fn finds_in(&self, value: &Value) -> bool {
        self.known.as_ref().is_some_and(|known| {
            let mut redacted = value.clone();
            known.value(&mut redacted);
            redacted != *value
        })
    }

    /// `message` without what any rule of `lunarlight-redact` or a secret
    /// the run knows would remove.
    pub(crate) fn message(&self, message: &str) -> String {
        self.messages.text(message).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn guard() -> Guard {
        Guard::new(vec![
            Secret::new("kepler-fake-secret-7d1e2f3a"),
            Secret::new("  "),
        ])
        .unwrap()
    }

    #[test]
    fn a_known_secret_is_found_in_text_and_in_an_escaped_string() {
        let guard = guard();
        assert!(guard.finds("{\"key\": \"kepler-fake-secret-7d1e2f3a\"}"));
        assert!(!guard.finds("{\"key\": \"[REDACTED]\"}"));
        let quoted = Guard::new(vec![Secret::new("pa\"ss\\word99")]).unwrap();
        let value = json!({"note": "pa\"ss\\word99"});
        assert!(!quoted.finds(&value.to_string()), "escaped in the text");
        assert!(quoted.finds_in(&value));
        assert!(quoted.finds_in(&json!({"pa\"ss\\word99": 1})), "in a key");
    }

    #[test]
    fn a_field_named_like_a_credential_is_no_secret() {
        // A shape names the fields of a response; `password` is one.
        let shape = json!({"properties": {"password": {"type": "string"}, "token": {}}});
        assert!(!guard().finds_in(&shape));
        assert!(!guard().finds(&shape.to_string()));
    }

    #[test]
    fn a_guard_that_knows_nothing_finds_nothing() {
        let guard = Guard::new(Vec::new()).unwrap();
        assert!(!guard.finds("kepler-fake-secret-7d1e2f3a"));
        assert!(!guard.finds_in(&json!("anything")));
    }

    #[test]
    fn a_message_loses_known_secrets_and_what_the_rules_remove() {
        let guard = guard();
        assert_eq!(
            guard.message("401 for kepler-fake-secret-7d1e2f3a"),
            "401 for [REDACTED]"
        );
        assert_eq!(
            guard.message("GET https://api.example/v1?access_token=abcdef123456 timed out"),
            "GET https://api.example/v1?access_token=[REDACTED] timed out"
        );
        assert_eq!(guard.message("the vendor said no"), "the vendor said no");
    }
}
