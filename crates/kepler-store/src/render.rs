//! The one form every file is written in, so the same value is the same
//! bytes (AGENTS.md rule 3).
//!
//! A JSON file is written through a [`serde_json::Value`]: an object of one
//! is a `BTreeMap`, so every key at every depth comes out sorted, whatever
//! order a type declares its fields in or a map hands its keys over in, a
//! `HashMap` included. It is indented by two spaces, with `": "` after a
//! key, `\n` between lines and one `\n` at the end. A number is written as
//! `serde_json` writes it: an integer in decimal, a float in the shortest
//! form that reads back to the same float. The stored types of
//! `kepler-model` hold no float; a vendor's published document may.
//!
//! That holds only while `serde_json` is built without `preserve_order`,
//! which keeps an object's keys in the order they were added. One crate in
//! the graph that asks for it turns it on for every crate, so `deny.toml`
//! refuses it, and the tests here fail with it.

use serde::Serialize;
use serde_json::Value;

/// `value` in the store's one form of JSON, ending in a newline.
///
/// # Errors
///
/// When `value` cannot be written as JSON: a map whose keys are not
/// strings, or a type whose `Serialize` fails.
pub fn to_json<T: Serialize + ?Sized>(value: &T) -> Result<String, serde_json::Error> {
    Ok(json(&serde_json::to_value(value)?))
}

/// A value already read into JSON, in the store's one form.
pub(crate) fn json(value: &Value) -> String {
    // A `Value` always writes: its keys are strings, and its numbers are
    // ones JSON holds.
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

/// `value` as TOML, after `header`, ending in exactly one newline.
pub(crate) fn toml<T: Serialize + ?Sized>(
    header: &str,
    value: &T,
) -> Result<String, toml::ser::Error> {
    let body = toml::to_string_pretty(value)?;
    let mut text = String::from(header);
    text.push_str(body.trim_end_matches('\n'));
    text.push('\n');
    Ok(text)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};

    use serde_json::json;

    use super::*;

    /// Its fields are declared out of order, and it nests.
    #[derive(Serialize)]
    struct Declared {
        zebra: u64,
        apple: Inner,
        mango: Vec<Inner>,
    }

    #[derive(Serialize)]
    struct Inner {
        yes: bool,
        no: Option<String>,
    }

    fn declared() -> Declared {
        Declared {
            zebra: 1,
            apple: Inner {
                yes: true,
                no: None,
            },
            mango: vec![Inner {
                yes: false,
                no: Some("x".to_owned()),
            }],
        }
    }

    #[test]
    fn every_key_at_every_depth_is_sorted_whatever_order_it_was_declared_in() {
        assert_eq!(
            to_json(&declared()).unwrap(),
            "{\n  \"apple\": {\n    \"no\": null,\n    \"yes\": true\n  },\n  \"mango\": [\n    {\n      \"no\": \"x\",\n      \"yes\": false\n    }\n  ],\n  \"zebra\": 1\n}\n"
        );
    }

    #[test]
    fn a_map_that_hands_its_keys_over_in_any_order_is_written_sorted() {
        let keys: Vec<String> = (0..200).map(|n| format!("k{n:03}")).collect();
        let hashed: HashMap<&str, usize> = keys
            .iter()
            .enumerate()
            .map(|(n, key)| (key.as_str(), n))
            .collect();
        let sorted: BTreeMap<&str, usize> = keys
            .iter()
            .enumerate()
            .map(|(n, key)| (key.as_str(), n))
            .collect();
        assert_eq!(to_json(&hashed).unwrap(), to_json(&sorted).unwrap());
    }

    #[test]
    fn the_same_value_is_the_same_bytes_and_reads_back_to_them() {
        let first = to_json(&declared()).unwrap();
        assert_eq!(to_json(&declared()).unwrap(), first);
        let read: Value = serde_json::from_str(&first).unwrap();
        assert_eq!(json(&read), first);
        assert!(first.ends_with("}\n") && !first.ends_with("\n\n"));
        assert!(!first.contains('\r') && !first.contains(" \n"));
    }

    #[test]
    fn a_float_is_written_in_its_shortest_form_and_stays_so() {
        let value = json!({"minimum": 0.1, "maximum": 1e300, "step": 2.50, "count": 7});
        let text = json(&value);
        assert_eq!(
            text,
            "{\n  \"count\": 7,\n  \"maximum\": 1e+300,\n  \"minimum\": 0.1,\n  \"step\": 2.5\n}\n"
        );
        let read: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json(&read), text);
    }

    #[test]
    fn toml_ends_in_one_newline_after_its_header() {
        let value = BTreeMap::from([("b", 2), ("a", 1)]);
        assert_eq!(
            toml("# header\n\n", &value).unwrap(),
            "# header\n\na = 1\nb = 2\n"
        );
    }
}
