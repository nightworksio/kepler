//! Which keys of an object look like ids, and so make it map-like (SPEC 3.5).
//!
//! The rule reads one key and nothing else: not the other keys of its
//! object, not how many objects were seen, not which came first. So whether
//! a value is modelled under `properties` or under `additionalProperties`
//! cannot depend on the order or the grouping of observations, and a merge
//! stays commutative and associative. An object whose keys all look like ids
//! is a map, and is modelled by `additionalProperties` alone; an object with
//! a few id-like keys beside named ones keeps the named ones as `properties`.

use crate::format::is_uuid;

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
    use super::id_like;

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
}
