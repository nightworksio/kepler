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
/// - **it is not a hostname**: two or more dot-separated DNS labels (letters,
///   digits and inner `-`) whose last is one of [`TLDS`], in any case:
///   `api.mollie.com`, `discord.gg`, `www.example.co.uk`. The list leaves
///   out every TLD that is also a word or an abbreviation a field ends in
///   (`id`, `at`, `in`, `as`, `us`, `is`, `me`, `to`, `info`, `name`, …), so
///   `user.id`, `created.at`, `host.name` and `client.as.org` stay names;
///   so does anything with `_` or `@` in it, which no hostname has;
/// - **it is not token-shaped**: more than 16 characters, letters and
///   digits only, at least one digit, and fewer than three characters a
///   word on average, or three or more runs of digits. A word is a run of
///   digits, a capital followed by small letters, a run of capitals, or a
///   run of small letters. `subscriptionCancellationReason`, `iso3166Alpha2Code`
///   and `oauth2ClientIdV2Enabled` are words; `Xk9mQ2pL7vR4tZ8wN3bY` and
///   `a8fk3qz9lm2x7yp4nr` are not. A token of letters alone cannot be told
///   from a name by its spelling, and is left to the map rule of SPEC 3.5;
/// - **`redactor` leaves it as it is**: a key that a rule by shape or a
///   known secret would remove from text is a credential, not a name.
#[must_use]
pub fn is_field_name(key: &str, redactor: &Redactor) -> bool {
    let bytes = key.as_bytes();
    spelled_as_a_name(bytes)
        && !id_like(key)
        && format::guess(key).is_none()
        && !is_hostname(bytes)
        && !is_token_shaped(bytes)
        && matches!(redactor.text(key), Cow::Borrowed(_))
}

/// The top-level domains that make a dotted key a hostname: the common
/// generic ones and the country codes vendors are hosted under, without any
/// that is also an English word or the last part of a dotted field's name.
pub const TLDS: &[&str] = &[
    "ai", "au", "br", "ca", "ch", "cloud", "cn", "co", "com", "de", "dev", "dk", "edu", "es", "eu",
    "fi", "fr", "gg", "gov", "ie", "io", "jp", "net", "nl", "nz", "org", "pl", "ru", "se", "tech",
    "uk", "xyz",
];

fn is_hostname(bytes: &[u8]) -> bool {
    let labels: Vec<&[u8]> = bytes.split(|byte| *byte == b'.').collect();
    labels.len() >= 2
        && bytes.len() <= 253
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && label
                    .iter()
                    .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
                && label.first() != Some(&b'-')
                && label.last() != Some(&b'-')
        })
        && labels.last().is_some_and(|tld| {
            TLDS.iter()
                .any(|known| tld.eq_ignore_ascii_case(known.as_bytes()))
        })
}

fn is_token_shaped(bytes: &[u8]) -> bool {
    if bytes.len() <= 16
        || !bytes.iter().all(u8::is_ascii_alphanumeric)
        || !bytes.iter().any(u8::is_ascii_digit)
    {
        return false;
    }
    let words = words(bytes);
    let digit_runs = words
        .iter()
        .filter(|word| word.first().is_some_and(u8::is_ascii_digit))
        .count();
    let capital_runs: Vec<usize> = bytes
        .split(|byte| !byte.is_ascii_uppercase())
        .map(<[u8]>::len)
        .filter(|run| *run >= 2)
        .collect();
    let has_capital = bytes.iter().any(u8::is_ascii_uppercase);
    // camelCase puts a capital after digits (`V2Enabled`); a unit or an
    // ordinal (`3xx`, `2nd`, `30ms`) is at most two small letters.
    let small_after_digits = words.windows(2).any(|pair| {
        matches!(pair, [digits, small] if digits.first().is_some_and(u8::is_ascii_digit)
            && small.len() >= 3
            && small.iter().all(u8::is_ascii_lowercase))
    });
    let unspeakable = words.iter().any(|word| {
        word.len() >= 4
            && word.iter().any(u8::is_ascii_lowercase)
            && !word.iter().any(|byte| b"aeiouyAEIOUY".contains(byte))
    });
    let letters = bytes
        .iter()
        .filter(|byte| byte.is_ascii_alphabetic())
        .count();
    let capitals = bytes
        .iter()
        .filter(|byte| byte.is_ascii_uppercase())
        .count();
    words.len() * 3 > bytes.len()
        || capitals * 5 > letters * 2
        || digit_runs >= 3
        || capital_runs.iter().any(|run| *run >= 6)
        || capital_runs.len() >= 3
        || (has_capital && small_after_digits)
        || unspeakable
}

/// The words of `bytes` (letters and digits): a run of digits, a capital
/// followed by small letters (`Reason`), a run of small letters, or a run
/// of capitals (`HTTP`), less its last when small letters follow it
/// (`HTTPServer` is `HTTP`, `Server`).
fn words(bytes: &[u8]) -> Vec<&[u8]> {
    #[derive(PartialEq, Clone, Copy)]
    enum Class {
        Digit,
        Upper,
        Lower,
    }
    let class = |byte: &u8| {
        if byte.is_ascii_digit() {
            Class::Digit
        } else if byte.is_ascii_uppercase() {
            Class::Upper
        } else {
            Class::Lower
        }
    };
    let mut starts = Vec::new();
    let mut previous: Option<Class> = None;
    let mut upper_run = 0_usize;
    for (at, byte) in bytes.iter().enumerate() {
        let now = class(byte);
        let start = match previous {
            Some(before) if before == now => None,
            // A capital then small letters: the capital already began the
            // word, unless it ended a run of capitals, where it begins one.
            Some(Class::Upper) if now == Class::Lower => (upper_run > 1).then(|| at - 1),
            None | Some(_) => Some(at),
        };
        starts.extend(start);
        upper_run = if now == Class::Upper {
            upper_run + 1
        } else {
            0
        };
        previous = Some(now);
    }
    let ends = starts.iter().skip(1).copied().chain([bytes.len()]);
    starts
        .iter()
        .zip(ends)
        .filter_map(|(start, end)| bytes.get(*start..end))
        .collect()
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
    fn a_hostname_is_data_and_a_dotted_name_is_not() {
        let redactor = redactor();
        for host in [
            "api.mollie.com",
            "status.example.io",
            "discord.gg",
            "www.example.co.uk",
            "hooks.slack.com",
            "example.nl",
            "cdn-1.example.cloud",
            "API.Example.COM",
            "my-app.dev",
        ] {
            assert!(!is_field_name(host, &redactor), "{host:?} is a hostname");
        }
        for name in [
            "@odata.nextLink",
            "@odata.context",
            "user.id",
            "user.name",
            "host.name",
            "event.created",
            "created.at",
            "client.as.org.name",
            "http.request.method",
            "metadata.order_id",
            "address.city",
            "data.attributes",
            "amount.value",
            "price.eur",
            "v1.2",
            "links.self.href",
            "details.cardNumber",
        ] {
            assert!(is_field_name(name, &redactor), "{name:?} is a name");
        }
    }

    /// Field names of the length the token rule reads, from Stripe, Mollie,
    /// GitHub and Discord, and some with digits in them.
    const LONG_NAMES: &[&str] = &[
        "subscriptionCancellationReason",
        "applicationFeeAmount",
        "billingAddressCollection",
        "consumerAccountHolder",
        "cardFingerprintVersion",
        "redirectUrlAfterPayment",
        "defaultBranchProtection",
        "allowSquashMergeCommitTitle",
        "premiumSubscriptionCount",
        "explicitContentFilterLevel",
        "mfaLevelRequiredForAdmins",
        "iso3166Alpha2Code",
        "oauth2ClientIdV2Enabled",
        "x509CertificateSha256Thumbprint",
        "base64EncodedPublicKey",
        "sha256ChecksumOfArchive",
        "eventTypeV1Payload2024",
        "HTTPServerErrorCount",
        "isACHDebitEnabled",
        "utf8EncodedDisplayName",
        "HTTP2ServerPushCount",
        "ISO8601DateTimeString",
        "maxRetries3xxResponses",
        "s3BucketRegionName",
        "ipv6AddressAllocation",
    ];

    #[test]
    fn a_long_name_is_a_name_and_a_token_is_not() {
        let redactor = redactor();
        for name in LONG_NAMES {
            assert!(is_field_name(name, &redactor), "{name:?} is a name");
        }
        for token in [
            "Xk9mQ2pL7vR4tZ8wN3bY",
            "a8fk3qz9lm2x7yp4nr",
            "q7GdW2kTn5ZbR8yHs4Lc",
            "AbcDefGhiJklMno1Pqr",
            "Rk3pQ8zLm2XwT7vNb9Yc",
            "7dKp2RsQ9wXy3ZmN",
        ] {
            assert!(!is_field_name(token, &redactor), "{token:?} is a token");
        }
    }

    #[test]
    fn generated_tokens_are_never_names() {
        // A fixed generator, so the test is the same on every run: tokens
        // of 17 to 40 characters drawn from letters and digits.
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
        let redactor = redactor();
        let mut state = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut tokens = 0;
        let mut names = Vec::new();
        for _ in 0..20_000 {
            let length = 17 + usize::try_from(next() % 24).unwrap();
            let token: String = (0..length)
                .map(|_| char::from(ALPHABET[usize::try_from(next() % 62).unwrap()]))
                .collect();
            if token.bytes().any(|byte| byte.is_ascii_digit()) {
                tokens += 1;
                if is_field_name(&token, &redactor) {
                    names.push(token);
                }
            }
        }
        // Spelling cannot tell every random run of letters from a word, so
        // a few in ten thousand pass (17 of this generator's 19,800 today);
        // those are left to the map rule, which reads behaviour across
        // samples (src/node.rs). The bound fails if the rule decays.
        assert!(tokens > 19_000);
        assert!(
            names.len() * 1000 <= tokens,
            "{} of {tokens} tokens were kept as names: {names:?}",
            names.len()
        );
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
