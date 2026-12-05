use kepler_model::Format;

use super::guess;

fn all(format: Format, texts: &[&str]) {
    for text in texts {
        assert_eq!(guess(text), Some(format), "{text:?} is {format:?}");
    }
}

fn none_of(format: Format, texts: &[&str]) {
    for text in texts {
        assert_ne!(guess(text), Some(format), "{text:?} is not {format:?}");
    }
}

#[test]
fn a_date_time_is_rfc_3339_with_an_offset() {
    all(
        Format::DateTime,
        &[
            "2026-12-05T05:00:00Z",
            "2026-12-05T05:00:00.123456+01:00",
            "2024-02-29t23:59:60z",
            "2026-12-05T05:00:00-08:00",
        ],
    );
    none_of(
        Format::DateTime,
        &[
            "2026-12-05 05:00:00Z",
            "2026-12-05T05:00:00",
            "2026-12-05T24:00:00Z",
            "2026-12-05T05:60:00Z",
            "2026-02-30T05:00:00Z",
            "2023-02-29T05:00:00Z",
            "2026-12-05T05:00:00.Z",
            "2026-12-05T05:00:00+0100",
            "2026-12-05T05:00:00+01:00 ",
            "Sat, 05 Dec 2026 05:00:00 GMT",
            "1733374800",
        ],
    );
}

#[test]
fn a_date_is_a_real_full_date() {
    all(Format::Date, &["2026-12-05", "2000-02-29", "0001-01-01"]);
    none_of(
        Format::Date,
        &[
            "2026-13-01",
            "2026-00-10",
            "2026-04-31",
            "1900-02-29",
            "2026-1-5",
            "2026/12/05",
            "05-12-2026",
            "2026-12-05T00:00:00Z",
        ],
    );
}

#[test]
fn a_uuid_is_eight_four_four_four_twelve_hex() {
    all(
        Format::Uuid,
        &[
            "123e4567-e89b-12d3-a456-426614174000",
            "00000000-0000-0000-0000-000000000000",
            "123E4567-E89B-12D3-A456-426614174000",
        ],
    );
    none_of(
        Format::Uuid,
        &[
            "123e4567e89b12d3a456426614174000",
            "123e4567-e89b-12d3-a456-42661417400g",
            "{123e4567-e89b-12d3-a456-426614174000}",
            "123e4567-e89b-12d3-a456-4266141740000",
        ],
    );
}

#[test]
fn a_uri_is_absolute_with_an_authority_or_a_urn_or_mailto() {
    all(
        Format::Uri,
        &[
            "https://api.mollie.com/v2/payments/tr_WDqYK6vllg",
            "http://localhost:8080",
            "wss://gateway.discord.gg/?v=10&encoding=json",
            "https://user@[::1]:443/path#frag",
            "https://example.com/a%20b",
            "urn:isbn:0451450523",
            "mailto:someone@example.com",
        ],
    );
    none_of(
        Format::Uri,
        &[
            "user:123",
            "12:30",
            "note: hello",
            "Re:Subject",
            "/v2/payments",
            "example.com",
            "https://",
            "https:///path",
            "https://:443/",
            "https://exa mple.com",
            "https://example.com/<script>",
            "https://example.com/a%2",
            "https://exämple.com",
            "urn:isbn",
            "file:///etc/hosts",
        ],
    );
}

#[test]
fn an_email_is_a_dot_atom_at_a_dotted_domain() {
    all(
        Format::Email,
        &[
            "someone@example.com",
            "first.last+tag@sub.example.co.uk",
            "o'brien@example.ie",
        ],
    );
    none_of(
        Format::Email,
        &[
            "@someone",
            "someone@",
            "someone@localhost",
            "some..one@example.com",
            ".someone@example.com",
            "someone@-example.com",
            "someone@example.c",
            "someone@example.123",
            "some one@example.com",
            "a@b@example.com",
            "\"quoted\"@example.com",
        ],
    );
}

#[test]
fn a_snowflake_is_seventeen_to_nineteen_digits() {
    all(
        Format::Snowflake,
        &[
            "41771983423143937",
            "175928847299117063",
            "1186764313375281284",
            "9223372036854775807",
        ],
    );
    none_of(
        Format::Snowflake,
        &[
            "4111111111111111",
            "316123456789",
            "9223372036854775808",
            "01186764313375281284",
            "11867643133752812840",
            "-175928847299117063",
            "1759288472991170.3",
        ],
    );
}

#[test]
fn an_iso_currency_is_a_known_code_in_capitals() {
    all(Format::IsoCurrency, &["EUR", "USD", "JPY", "XCG", "HRK"]);
    none_of(
        Format::IsoCurrency,
        &["eur", "Eur", "ABC", "EURO", "EU", "URL", "API", "GET"],
    );
}

#[test]
fn an_iban_is_shaped_and_its_check_holds() {
    all(
        Format::IbanShaped,
        &[
            "NL91ABNA0417164300",
            "NL91 ABNA 0417 1643 00",
            "DE89370400440532013000",
            "GB82WEST12345698765432",
            "BE68539007547034",
        ],
    );
    none_of(
        Format::IbanShaped,
        &[
            "NL92ABNA0417164300",
            "nl91abna0417164300",
            "NL91  ABNA 0417 1643 00",
            "NL91ABNA 0417164300",
            "NL91 ABNA 0417 1643 00 ",
            "NL91ABNA",
            "PO1234567890123456",
            "1234ABNA0417164300",
        ],
    );
}

#[test]
fn no_string_has_two_formats_and_words_have_none() {
    for text in [
        "",
        "paid",
        "open",
        "true",
        "null",
        "0",
        "12",
        "abc-def",
        "hello world",
        "tr_WDqYK6vllg",
    ] {
        assert_eq!(guess(text), None, "{text:?}");
    }
}
