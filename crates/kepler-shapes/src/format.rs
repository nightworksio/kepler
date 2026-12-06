//! The format a string is guessed to have (SPEC 3.5).
//!
//! Each rule reads the whole string and accepts only what its format writes,
//! so an ordinary word is never guessed to be one. The rules are disjoint: no
//! string has two formats, which is what lets a node's guess be the one
//! format every one of its strings has (see `Vote`), whatever order they came
//! in. Each rule is written out by hand rather than with a parser, so the PHP
//! port of SPEC 7.5 can follow it line by line.

use kepler_model::Format;

/// The format `text` has, if it has one of SPEC 3.5's.
///
/// - **date-time**: RFC 3339 `date-time`: `2026-12-05T05:00:00Z`, with an
///   optional fraction and an offset that is `Z` or `±hh:mm`. `T` and `Z`
///   may be lowercase. The date is a real one, the hour at most 23, the
///   minute at most 59 and the second at most 60 (a leap second).
/// - **date**: RFC 3339 `full-date`: `2026-12-05`, a real date.
/// - **uuid**: `8-4-4-4-12` hexadecimal digits, in either case.
/// - **uri**: an absolute URI with an authority (`https://host/…`,
///   `wss://host`), or a `urn:` or `mailto:` one. Its scheme is a letter
///   then letters, digits, `+`, `-` and `.`; it is printable ASCII without
///   a space or ``"<>\^`{|}``, and every `%` starts an escape. `user:123` is
///   not one.
/// - **email**: `local@domain`, the local part a dot-atom of at most 64
///   characters, the domain at least two labels of letters, digits and
///   inner `-`, the last of them two or more letters. At most 254 in all.
/// - **snowflake**: 17 to 19 digits without a leading zero, at most
///   `i64::MAX`. Fewer digits would take in card and phone numbers (E.164
///   allows 15); a Discord snowflake has had 17 digits since 2015.
/// - **iso-currency**: one of the ISO 4217 codes, in capitals: `EUR`. Lower
///   case is not taken, since `all`, `top` and `try` are codes too.
/// - **iban-shaped**: two capitals, two check digits and 11 to 30 capitals
///   or digits, 15 to 34 in all, written whole or in groups of four with
///   single spaces, whose ISO 7064 check (mod 97) holds.
#[must_use]
pub fn guess(text: &str) -> Option<Format> {
    let bytes = text.as_bytes();
    if is_date_time(bytes) {
        Some(Format::DateTime)
    } else if is_date(bytes) {
        Some(Format::Date)
    } else if is_uuid(bytes) {
        Some(Format::Uuid)
    } else if is_uri(bytes) {
        Some(Format::Uri)
    } else if is_email(bytes) {
        Some(Format::Email)
    } else if is_snowflake(bytes) {
        Some(Format::Snowflake)
    } else if is_iso_currency(bytes) {
        Some(Format::IsoCurrency)
    } else if is_iban_shaped(bytes) {
        Some(Format::IbanShaped)
    } else {
        None
    }
}

/// The value of `digits`, all of them ASCII digits, or `None`.
fn number(digits: &[u8]) -> Option<u32> {
    if digits.is_empty() {
        return None;
    }
    digits.iter().try_fold(0_u32, |sum, &digit| {
        digit
            .is_ascii_digit()
            .then(|| sum * 10 + u32::from(digit - b'0'))
    })
}

/// Two digits at `at`, at most `max`.
fn two_digits(bytes: &[u8], at: usize, max: u32) -> bool {
    bytes
        .get(at..at + 2)
        .and_then(number)
        .is_some_and(|value| value <= max)
}

/// RFC 3339 `full-date`, at the start of `bytes`.
fn starts_with_date(bytes: &[u8]) -> bool {
    let (Some(year), Some(month), Some(day)) = (
        bytes.get(0..4).and_then(number),
        bytes.get(5..7).and_then(number),
        bytes.get(8..10).and_then(number),
    ) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    bytes.get(4) == Some(&b'-') && bytes.get(7) == Some(&b'-') && (1..=days).contains(&day)
}

fn is_date(bytes: &[u8]) -> bool {
    bytes.len() == 10 && starts_with_date(bytes)
}

fn is_date_time(bytes: &[u8]) -> bool {
    // date "T" hh ":" mm ":" ss, at 0..19.
    let time = starts_with_date(bytes)
        && matches!(bytes.get(10), Some(b'T' | b't'))
        && two_digits(bytes, 11, 23)
        && bytes.get(13) == Some(&b':')
        && two_digits(bytes, 14, 59)
        && bytes.get(16) == Some(&b':')
        && two_digits(bytes, 17, 60);
    if !time {
        return false;
    }
    let mut rest = bytes.get(19..).unwrap_or_default();
    if let Some((b'.', fraction)) = rest.split_first() {
        let digits = fraction.iter().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return false;
        }
        rest = fraction.get(digits..).unwrap_or_default();
    }
    match rest {
        [b'Z' | b'z'] => true,
        [b'+' | b'-', ..] => {
            rest.len() == 6
                && two_digits(rest, 1, 23)
                && rest.get(3) == Some(&b':')
                && two_digits(rest, 4, 59)
        }
        _ => false,
    }
}

pub(crate) fn is_uuid(bytes: &[u8]) -> bool {
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

fn is_uri(bytes: &[u8]) -> bool {
    let printable = bytes.iter().all(|byte| {
        byte.is_ascii_graphic()
            && !matches!(byte, b'"' | b'<' | b'>' | b'\\' | b'^' | b'`')
            && !matches!(byte, b'{' | b'|' | b'}')
    });
    if !printable || !escapes_are_whole(bytes) {
        return false;
    }
    let Some(colon) = bytes.iter().position(|byte| *byte == b':') else {
        return false;
    };
    let (scheme, rest) = bytes.split_at(colon);
    let rest = rest.get(1..).unwrap_or_default();
    let scheme_ok = scheme.first().is_some_and(u8::is_ascii_alphabetic)
        && scheme
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'));
    if !scheme_ok {
        return false;
    }
    if scheme.eq_ignore_ascii_case(b"urn") {
        // urn:<nid>:<nss>, the nid a letter or digit then up to 31 more,
        // with `-`.
        let Some(colon) = rest.iter().position(|byte| *byte == b':') else {
            return false;
        };
        let (nid, nss) = rest.split_at(colon);
        return (1..=32).contains(&nid.len())
            && nid.first().is_some_and(u8::is_ascii_alphanumeric)
            && nid
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
            && nss.len() > 1;
    }
    if scheme.eq_ignore_ascii_case(b"mailto") {
        return rest.contains(&b'@') && rest.len() > 2;
    }
    let Some(after) = rest.strip_prefix(b"//") else {
        return false;
    };
    let end = after
        .iter()
        .position(|byte| matches!(byte, b'/' | b'?' | b'#'))
        .unwrap_or(after.len());
    let authority = after.get(..end).unwrap_or_default();
    let host = authority
        .iter()
        .rposition(|byte| *byte == b'@')
        .map_or(authority, |at| authority.get(at + 1..).unwrap_or_default());
    // The host is what is left before a port; an IPv6 literal is bracketed.
    let host = if host.first() == Some(&b'[') {
        host
    } else {
        host.split(|byte| *byte == b':').next().unwrap_or_default()
    };
    !host.is_empty()
}

/// Every `%` is followed by two hexadecimal digits.
fn escapes_are_whole(bytes: &[u8]) -> bool {
    bytes.iter().enumerate().all(|(at, byte)| {
        *byte != b'%'
            || bytes
                .get(at + 1..at + 3)
                .is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit))
    })
}

fn is_email(bytes: &[u8]) -> bool {
    if bytes.len() > 254 {
        return false;
    }
    let Some(at) = bytes.iter().position(|byte| *byte == b'@') else {
        return false;
    };
    let (local, domain) = bytes.split_at(at);
    let domain = domain.get(1..).unwrap_or_default();
    let atom = |byte: &u8| byte.is_ascii_alphanumeric() || b"!#$%&'*+/=?^_`{|}~-".contains(byte);
    let local_ok = (1..=64).contains(&local.len())
        && local
            .split(|byte| *byte == b'.')
            .all(|part| !part.is_empty() && part.iter().all(atom));
    if !local_ok {
        return false;
    }
    let labels: Vec<&[u8]> = domain.split(|byte| *byte == b'.').collect();
    let labels_ok = labels.len() >= 2
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && label
                    .iter()
                    .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
                && label.first() != Some(&b'-')
                && label.last() != Some(&b'-')
        });
    labels_ok
        && labels
            .last()
            .is_some_and(|tld| tld.len() >= 2 && tld.iter().all(u8::is_ascii_alphabetic))
}

fn is_snowflake(bytes: &[u8]) -> bool {
    (17..=19).contains(&bytes.len())
        && bytes.first() != Some(&b'0')
        && bytes.iter().all(u8::is_ascii_digit)
        && std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| text.parse::<i64>().ok())
            .is_some()
}

/// The codes of ISO 4217, current and recently withdrawn (an API may still
/// write `HRK` or `SLL`), in order, so a code is found by binary search.
const CURRENCIES: &[&[u8; 3]] = &[
    b"AED", b"AFN", b"ALL", b"AMD", b"ANG", b"AOA", b"ARS", b"AUD", b"AWG", b"AZN", b"BAM", b"BBD",
    b"BDT", b"BGN", b"BHD", b"BIF", b"BMD", b"BND", b"BOB", b"BOV", b"BRL", b"BSD", b"BTN", b"BWP",
    b"BYN", b"BZD", b"CAD", b"CDF", b"CHE", b"CHF", b"CHW", b"CLF", b"CLP", b"CNY", b"COP", b"COU",
    b"CRC", b"CUC", b"CUP", b"CVE", b"CZK", b"DJF", b"DKK", b"DOP", b"DZD", b"EGP", b"ERN", b"ETB",
    b"EUR", b"FJD", b"FKP", b"GBP", b"GEL", b"GHS", b"GIP", b"GMD", b"GNF", b"GTQ", b"GYD", b"HKD",
    b"HNL", b"HRK", b"HTG", b"HUF", b"IDR", b"ILS", b"INR", b"IQD", b"IRR", b"ISK", b"JMD", b"JOD",
    b"JPY", b"KES", b"KGS", b"KHR", b"KMF", b"KPW", b"KRW", b"KWD", b"KYD", b"KZT", b"LAK", b"LBP",
    b"LKR", b"LRD", b"LSL", b"LYD", b"MAD", b"MDL", b"MGA", b"MKD", b"MMK", b"MNT", b"MOP", b"MRU",
    b"MUR", b"MVR", b"MWK", b"MXN", b"MXV", b"MYR", b"MZN", b"NAD", b"NGN", b"NIO", b"NOK", b"NPR",
    b"NZD", b"OMR", b"PAB", b"PEN", b"PGK", b"PHP", b"PKR", b"PLN", b"PYG", b"QAR", b"RON", b"RSD",
    b"RUB", b"RWF", b"SAR", b"SBD", b"SCR", b"SDG", b"SEK", b"SGD", b"SHP", b"SLE", b"SLL", b"SOS",
    b"SRD", b"SSP", b"STN", b"SVC", b"SYP", b"SZL", b"THB", b"TJS", b"TMT", b"TND", b"TOP", b"TRY",
    b"TTD", b"TWD", b"TZS", b"UAH", b"UGX", b"USD", b"USN", b"UYI", b"UYU", b"UYW", b"UZS", b"VED",
    b"VES", b"VND", b"VUV", b"WST", b"XAF", b"XAG", b"XAU", b"XBA", b"XBB", b"XBC", b"XBD", b"XCD",
    b"XCG", b"XDR", b"XOF", b"XPD", b"XPF", b"XPT", b"XSU", b"XTS", b"XUA", b"XXX", b"YER", b"ZAR",
    b"ZMW", b"ZWG", b"ZWL",
];

fn is_iso_currency(bytes: &[u8]) -> bool {
    <&[u8; 3]>::try_from(bytes).is_ok_and(|code| CURRENCIES.binary_search(&code).is_ok())
}

fn is_iban_shaped(bytes: &[u8]) -> bool {
    // Whole, or in groups of four with one space between: every fifth
    // character a space, and no space at the end.
    let spaced = bytes.contains(&b' ');
    if spaced
        && (bytes.last() == Some(&b' ')
            || bytes
                .iter()
                .enumerate()
                .any(|(at, byte)| (*byte == b' ') != (at % 5 == 4)))
    {
        return false;
    }
    let compact: Vec<u8> = bytes.iter().copied().filter(|byte| *byte != b' ').collect();
    let shaped = (15..=34).contains(&compact.len())
        && compact
            .get(..2)
            .is_some_and(|country| country.iter().all(u8::is_ascii_uppercase))
        && compact
            .get(2..4)
            .is_some_and(|check| check.iter().all(u8::is_ascii_digit))
        && compact
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit());
    if !shaped {
        return false;
    }
    // ISO 7064 mod 97-10: the first four moved to the end, each letter
    // written as 10 to 35, and the number read mod 97 is 1.
    let (head, tail) = compact.split_at(4);
    let remainder = tail.iter().chain(head).fold(0_u32, |sum, byte| {
        if byte.is_ascii_digit() {
            (sum * 10 + u32::from(byte - b'0')) % 97
        } else {
            (sum * 100 + u32::from(byte - b'A') + 10) % 97
        }
    });
    remainder == 1
}

#[cfg(test)]
mod tests;
