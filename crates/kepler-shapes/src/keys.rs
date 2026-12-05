//! Which keys of an object are the names of fields, and which are data
//! (SPEC 3.5).
//!
//! A property's name is written into the shape, and the shape is committed
//! to git. So a key is kept as a name only when it looks like one
//! ([`is_field_name`]); every other key is data (an id, an address, a date,
//! a token) and its value is modelled under `additionalProperties`, the key
//! itself never written (AGENTS.md rule 1).
//!
//! The rule reads one key and nothing else: not the other keys of its
//! object, not how many objects were seen, not which came first. So whether
//! a value is modelled under `properties` or under `additionalProperties`
//! cannot depend on the order or the grouping of observations, and a merge
//! stays commutative and associative. An object whose keys are all data is
//! a map, and is modelled by `additionalProperties` alone; an object with a
//! few such keys beside named ones keeps the named ones as `properties`.

use std::borrow::Cow;

use lunarlight_redact::Redactor;

use crate::format::{self, is_uuid};

/// The longest key that may be a field's name. A longer one is data.
pub const MAX_FIELD_NAME: usize = 64;

/// Whether `key` is kept in a shape as a property's name.
///
/// It is when all of these hold, and is data otherwise:
///
/// - **it is spelled as a name**: 1 to [`MAX_FIELD_NAME`] ASCII characters,
///   the first a letter, `_`, `$` or `@`, every other a letter, a digit,
///   `_`, `-` or `.`. That keeps `snake_case`, `camelCase`, `kebab-case`,
///   `x-foo`, `_links`, `$ref`, `@type` and `@odata.nextLink`, and refuses
///   an email address, a URL, anything with a space, a `:` or a `/`, and
///   anything that starts with a digit;
/// - **it is not [`id_like`]**;
/// - **it has no format** [`guess_format`](crate::guess_format) knows: an
///   IBAN, a currency code, a snowflake or a UUID used as a key is data;
/// - **`redactor` leaves it as it is**: a key that a rule by shape or a
///   known secret would remove from text is a credential, not a name.
#[must_use]
pub fn is_field_name(key: &str, redactor: &Redactor) -> bool {
    spelled_as_a_name(key.as_bytes())
        && !id_like(key)
        && format::guess(key).is_none()
        && matches!(redactor.text(key), Cow::Borrowed(_))
}

fn spelled_as_a_name(bytes: &[u8]) -> bool {
    let Some((first, rest)) = bytes.split_first() else {
        return false;
    };
    bytes.len() <= MAX_FIELD_NAME
        && (first.is_ascii_alphabetic() || matches!(first, b'_' | b'$' | b'@'))
        && rest
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

/// Whether `key` looks like an id or another value written as a key, rather
/// than a field's name.
///
/// It does when it is one of:
///
/// - **an integer**: 1 to 20 ASCII digits, e.g. `42` or a snowflake. A list
///   that PHP wrote as an object is keyed so.
/// - **a UUID**: `8-4-4-4-12` hexadecimal digits.
/// - **a hexadecimal digest**: 16 to 128 hexadecimal digits, e.g. a Mongo
///   `ObjectId` or a SHA.
/// - **a ULID**: 26 characters of Crockford's base 32 in capitals, the
///   first `0` to `7`.
/// - **a prefixed id**: 1 to 8 lowercase letters, `_`, then at least 8
///   letters and digits among which a digit, a capital and a small letter,
///   e.g. Mollie's `tr_WDqYK6vllg` or Stripe's `cus_NffrFeUfNV2Hib`. A
///   field's name in `snake_case` has no capital, so it is not one.
/// - **a date**: `YYYY-MM-DD`, the key of a series by day.
#[must_use]
pub fn id_like(key: &str) -> bool {
    let bytes = key.as_bytes();
    is_integer(bytes)
        || is_uuid(bytes)
        || is_digest(bytes)
        || is_ulid(bytes)
        || is_prefixed(bytes)
        || crate::format::guess(key) == Some(kepler_model::Format::Date)
}

fn is_integer(bytes: &[u8]) -> bool {
    (1..=20).contains(&bytes.len()) && bytes.iter().all(u8::is_ascii_digit)
}

fn is_digest(bytes: &[u8]) -> bool {
    (16..=128).contains(&bytes.len()) && bytes.iter().all(u8::is_ascii_hexdigit)
}

fn is_ulid(bytes: &[u8]) -> bool {
    bytes.len() == 26
        && bytes
            .first()
            .is_some_and(|first| (b'0'..=b'7').contains(first))
        && bytes.iter().all(|byte| {
            byte.is_ascii_digit()
                || (byte.is_ascii_uppercase() && !matches!(byte, b'I' | b'L' | b'O' | b'U'))
        })
}

fn is_prefixed(bytes: &[u8]) -> bool {
    let Some(underscore) = bytes.iter().position(|byte| *byte == b'_') else {
        return false;
    };
    let (prefix, rest) = bytes.split_at(underscore);
    let rest = rest.get(1..).unwrap_or_default();
    (1..=8).contains(&prefix.len())
        && prefix.iter().all(u8::is_ascii_lowercase)
        && rest.len() >= 8
        && rest.iter().all(u8::is_ascii_alphanumeric)
        && rest.iter().any(u8::is_ascii_digit)
        && rest.iter().any(u8::is_ascii_uppercase)
        && rest.iter().any(u8::is_ascii_lowercase)
}

#[cfg(test)]
mod tests {
    use lunarlight_redact::Redactor;

    use super::{MAX_FIELD_NAME, id_like, is_field_name};

    #[test]
    fn ids_and_dates_are_id_like() {
        for key in [
            "0",
            "42",
            "175928847299117063",
            "123e4567-e89b-12d3-a456-426614174000",
            "507f1f77bcf86cd799439011",
            "da39a3ee5e6b4b0d3255bfef95601890afd80709",
            "01ARZ3NDEKTSV4RRFFQ69G5FAV",
            "tr_WDqYK6vllg",
            "cus_NffrFeUfNV2Hib",
            "pm_1MqLiJLkdIwHu7ixUEgbFdYF",
            "2026-12-05",
        ] {
            assert!(id_like(key), "{key:?}");
        }
    }

    #[test]
    fn the_names_of_fields_are_not() {
        for key in [
            "",
            "id",
            "status",
            "createdAt",
            "created_at",
            "address_line2",
            "user_settings2024",
            "_links",
            "x-kepler",
            "v2",
            "deadbeef",
            "EUR",
            "2026-13-05",
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        ] {
            assert!(!id_like(key), "{key:?}");
        }
    }

    fn redactor() -> Redactor {
        Redactor::builder().build().unwrap()
    }

    #[test]
    fn the_names_vendors_write_are_field_names() {
        let redactor = redactor();
        for key in [
            "id",
            "status",
            "created_at",
            "createdAt",
            "content-type",
            "x-foo",
            "x-ratelimit-remaining",
            "_links",
            "_embedded",
            "$ref",
            "$schema",
            "@type",
            "@context",
            "@odata.nextLink",
            "address_line2",
            "v2",
            "EURO",
            "password",
            "token",
            "access_token",
            "refresh_token",
            "client_secret",
            "api_key",
            "authorization",
            "next_page_token",
            "privateKey",
            "a",
            &"z".repeat(MAX_FIELD_NAME),
        ] {
            assert!(is_field_name(key, &redactor), "{key:?}");
        }
    }

    #[test]
    fn data_written_as_a_key_is_not_a_field_name() {
        let redactor = redactor();
        for key in [
            "",
            "someone@example.com",
            "https://example.com/hook",
            "urn:isbn:0451450523",
            "NL91ABNA0417164300",
            "EUR",
            "2026-12-05",
            "2026-12-05T05:00:00Z",
            "175928847299117063",
            "123e4567-e89b-12d3-a456-426614174000",
            "tr_WDqYK6vllg",
            "ghp_0123456789abcdefghijABCDEFGHIJ012345",
            "AKIAIOSFODNN7EXAMPLE",
            "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
            "has space",
            "a/b",
            "a:b",
            "a$b",
            "a@b",
            "2fa",
            "ünïcode",
            "name\n",
            &"z".repeat(MAX_FIELD_NAME + 1),
        ] {
            assert!(!is_field_name(key, &redactor), "{key:?}");
        }
    }
}
