//! The published JSON Schemas, generated from the types serde writes.
//!
//! `schemas/{shape,finding,run}.schema.json` at the root of the repository
//! are what [`Document::render`] returns, byte for byte: a test holds the
//! files to it, and `just schemas` rewrites them from it. So the published
//! description cannot drift from the code.

use std::fmt;

use schemars::Schema;

use crate::finding::Finding;
use crate::run::Run;
use crate::shape::Shape;

/// One published schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Document {
    /// `shape.schema.json`: a file under `.kepler/shapes/`.
    Shape,
    /// `finding.schema.json`: one finding, as `findings.json` and the JSON
    /// report hold them.
    Finding,
    /// `run.schema.json`: a file under `.kepler/runs/`.
    Run,
}

impl Document {
    /// Every published schema.
    pub const ALL: [Self; 3] = [Self::Shape, Self::Finding, Self::Run];

    /// The schema's short name, e.g. `shape`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Shape => "shape",
            Self::Finding => "finding",
            Self::Run => "run",
        }
    }

    /// The schema's file name under `schemas/`, e.g. `shape.schema.json`.
    #[must_use]
    pub const fn file(self) -> &'static str {
        match self {
            Self::Shape => "shape.schema.json",
            Self::Finding => "finding.schema.json",
            Self::Run => "run.schema.json",
        }
    }

    /// The schema whose short name is `name`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|document| document.name() == name)
    }

    /// The schema, as JSON Schema 2020-12.
    #[must_use]
    pub fn schema(self) -> Schema {
        match self {
            Self::Shape => schemars::schema_for!(Shape),
            Self::Finding => schemars::schema_for!(Finding),
            Self::Run => schemars::schema_for!(Run),
        }
    }

    /// The schema as it is published: indented by two spaces, keys in
    /// order, and ending with a newline.
    ///
    /// # Errors
    ///
    /// When serde cannot write the schema, which a schema of plain JSON
    /// values never gives.
    pub fn render(self) -> Result<String, serde_json::Error> {
        let mut text = serde_json::to_string_pretty(&self.schema())?;
        text.push('\n');
        Ok(text)
    }
}

impl fmt::Display for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use regex::Regex;
    use serde::Serialize;
    use serde_json::{Value, json};

    use super::*;

    /// Each schema as it is checked in.
    fn published(document: Document) -> &'static str {
        match document {
            Document::Shape => include_str!("../../../schemas/shape.schema.json"),
            Document::Finding => include_str!("../../../schemas/finding.schema.json"),
            Document::Run => include_str!("../../../schemas/run.schema.json"),
        }
    }

    /// What JSON Schema calls the type of `value`.
    fn kind(value: &Value) -> &'static str {
        match value {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(number) if number.is_f64() => "number",
            Value::Number(_) => "integer",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        }
    }

    /// Every way `value`, found at `at`, breaks `schema`, which is `root`
    /// or a part of it.
    ///
    /// It knows the keywords the generated schemas use and panics on any
    /// other, so a keyword the generator starts to write is never passed
    /// over. `format` is an annotation, as 2020-12 reads it, and is not
    /// checked.
    fn broken(root: &Value, schema: &Value, value: &Value, at: &str, found: &mut Vec<String>) {
        let rules = schema.as_object().unwrap();
        for (keyword, rule) in rules {
            match keyword.as_str() {
                "$schema" | "$defs" | "title" | "description" | "format" => {}
                "required" | "properties" | "patternProperties" | "additionalProperties" => {
                    object(root, rules, keyword, rule, value, at, found);
                }
                "pattern" => {
                    let pattern = Regex::new(rule.as_str().unwrap()).unwrap();
                    if value.as_str().is_some_and(|text| !pattern.is_match(text)) {
                        found.push(format!("{at} does not match {rule}"));
                    }
                }
                "$ref" => {
                    let name = rule.as_str().unwrap().strip_prefix("#/$defs/").unwrap();
                    broken(root, &root["$defs"][name], value, at, found);
                }
                "type" => {
                    let allowed: Vec<&str> = match rule {
                        Value::Array(several) => several.iter().filter_map(Value::as_str).collect(),
                        one => one.as_str().into_iter().collect(),
                    };
                    let is = kind(value);
                    let integer_as_number = is == "integer" && allowed.contains(&"number");
                    if !allowed.contains(&is) && !integer_as_number {
                        found.push(format!("{at} is {is}"));
                    }
                }
                "const" => {
                    if value != rule {
                        found.push(format!("{at} is not {rule}"));
                    }
                }
                "minimum" => {
                    if value
                        .as_f64()
                        .is_some_and(|number| Some(number) < rule.as_f64())
                    {
                        found.push(format!("{at} is below {rule}"));
                    }
                }
                "maximum" => {
                    if value
                        .as_f64()
                        .is_some_and(|number| Some(number) > rule.as_f64())
                    {
                        found.push(format!("{at} is above {rule}"));
                    }
                }
                "items" => {
                    for (index, item) in value.as_array().into_iter().flatten().enumerate() {
                        broken(root, rule, item, &format!("{at}/{index}"), found);
                    }
                }
                "uniqueItems" => {
                    let items = value.as_array().map(Vec::as_slice).unwrap_or_default();
                    for (index, item) in items.iter().enumerate() {
                        if items[..index].contains(item) {
                            found.push(format!("{at}/{index} repeats an item"));
                        }
                    }
                }
                "anyOf" | "oneOf" => {
                    let matched = rule
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|alternative| {
                            let mut inner = Vec::new();
                            broken(root, alternative, value, at, &mut inner);
                            inner.is_empty()
                        })
                        .count();
                    let fits = if keyword == "oneOf" {
                        matched == 1
                    } else {
                        matched >= 1
                    };
                    if !fits {
                        found.push(format!(
                            "{at} matches {matched} of the {keyword} alternatives"
                        ));
                    }
                }
                unknown => panic!("the validator does not know the keyword {unknown}"),
            }
        }
    }

    /// The keywords of [`broken`] about an object's keys: `rules` is the
    /// schema `keyword` is one key of.
    fn object(
        root: &Value,
        rules: &serde_json::Map<String, Value>,
        keyword: &str,
        rule: &Value,
        value: &Value,
        at: &str,
        found: &mut Vec<String>,
    ) {
        let Some(object) = value.as_object() else {
            return;
        };
        let patterns = |patterns: &Value| -> Vec<Regex> {
            patterns
                .as_object()
                .into_iter()
                .flat_map(|patterns| patterns.keys())
                .map(|pattern| Regex::new(pattern).unwrap())
                .collect()
        };
        match keyword {
            "required" => {
                for key in rule.as_array().unwrap() {
                    if !object.contains_key(key.as_str().unwrap()) {
                        found.push(format!("{at} has no {key}"));
                    }
                }
            }
            "properties" => {
                for (key, part) in rule.as_object().unwrap() {
                    if let Some(inner) = object.get(key) {
                        broken(root, part, inner, &format!("{at}/{key}"), found);
                    }
                }
            }
            "patternProperties" => {
                for (pattern, (_, part)) in patterns(rule).iter().zip(rule.as_object().unwrap()) {
                    for (key, inner) in object.iter().filter(|(key, _)| pattern.is_match(key)) {
                        broken(root, part, inner, &format!("{at}/{key}"), found);
                    }
                }
            }
            "additionalProperties" => {
                let declared = rules.get("properties").and_then(Value::as_object);
                let patterns = rules
                    .get("patternProperties")
                    .map(patterns)
                    .unwrap_or_default();
                for (key, inner) in object {
                    if declared.is_some_and(|declared| declared.contains_key(key))
                        || patterns.iter().any(|pattern| pattern.is_match(key))
                    {
                        continue;
                    }
                    match rule {
                        Value::Bool(true) => {}
                        Value::Bool(false) => found.push(format!("{at} has the unknown key {key}")),
                        part => broken(root, part, inner, &format!("{at}/{key}"), found),
                    }
                }
            }
            other => unreachable!("{other} is not a keyword about keys"),
        }
    }

    /// Every way `value` breaks the published `document`, sorted.
    fn refused(document: Document, value: &impl Serialize) -> Vec<String> {
        let schema: Value = serde_json::from_str(published(document)).unwrap();
        let value = serde_json::to_value(value).unwrap();
        let mut found = Vec::new();
        broken(&schema, &schema, &value, "#", &mut found);
        found.sort();
        found
    }

    #[test]
    fn every_specimen_is_valid_against_its_published_schema() {
        assert_eq!(
            refused(Document::Shape, &crate::tests::shape()),
            [] as [&str; 0]
        );
        assert_eq!(
            refused(Document::Run, &crate::tests::run()),
            [] as [&str; 0]
        );
        for finding in crate::tests::findings() {
            assert_eq!(
                refused(Document::Finding, &finding),
                [] as [&str; 0],
                "{finding:?}"
            );
        }
    }

    #[test]
    fn a_document_the_types_would_refuse_is_refused_by_the_schema_too() {
        let mut finding = serde_json::to_value(&crate::tests::findings()[3]).unwrap();
        finding["cause"]["signal"]["extra"] = json!(1);
        finding["state"] = json!("closed");
        finding["vendor"] = json!("Mollie");
        finding["id"] = json!("2B6834AEE447EE28");
        assert_eq!(
            refused(Document::Finding, &finding),
            [
                "#/cause matches 0 of the oneOf alternatives",
                "#/id does not match \"^[0-9a-f]{16}$\"",
                "#/state matches 0 of the oneOf alternatives",
                "#/vendor does not match \"^[a-z0-9][a-z0-9_-]{0,63}$\"",
            ]
        );

        let mut shape = serde_json::to_value(crate::tests::shape()).unwrap();
        shape["schema"]["x-kepler"]["seen"] = json!(20.5);
        shape["schema"]["properties"]["id"]["type"] = json!("float");
        shape["schema"]["required"] = json!(["id", "id"]);
        shape["endpoint"] = json!("GET payments");
        assert_eq!(
            refused(Document::Shape, &shape),
            [
                format!(
                    "#/endpoint does not match {}",
                    serde_json::to_string(crate::Endpoint::PATTERN).unwrap()
                ),
                "#/schema/properties/id/type matches 0 of the anyOf alternatives".to_owned(),
                "#/schema/required/1 repeats an item".to_owned(),
                "#/schema/x-kepler/seen is number".to_owned(),
            ]
        );

        let mut run = serde_json::to_value(crate::tests::run()).unwrap();
        run["probes"][0]["status"] = json!(70000);
        run["budget"]["Mollie"] = json!({ "used": 1, "limit": 1 });
        run.as_object_mut().unwrap().remove("finished");
        assert_eq!(
            refused(Document::Run, &run),
            [
                "# has no \"finished\"",
                "#/budget has the unknown key Mollie",
                "#/probes/0/status is above 65535",
            ]
        );
    }

    #[test]
    #[should_panic(expected = "the validator does not know the keyword maxLength")]
    fn a_keyword_the_validator_does_not_know_is_not_passed_over() {
        let schema = json!({ "maxLength": 3 });
        broken(&schema, &schema, &json!("abcd"), "", &mut Vec::new());
    }

    #[test]
    fn the_published_schemas_are_the_ones_the_types_generate() {
        for document in Document::ALL {
            let generated = document.render().unwrap();
            assert!(
                published(document) == generated,
                "schemas/{} is not what the types generate; run `just schemas` and commit the result",
                document.file()
            );
        }
    }

    #[test]
    fn rendering_twice_gives_the_same_bytes() {
        for document in Document::ALL {
            assert_eq!(document.render().unwrap(), document.render().unwrap());
        }
    }

    /// Every `type` keyword in `value` whose value is, or holds, `number`.
    fn floats(value: &Value, at: &str, found: &mut Vec<String>) {
        match value {
            Value::Object(object) => {
                for (key, inner) in object {
                    let here = format!("{at}/{key}");
                    if key == "type"
                        && (inner == "number"
                            || inner
                                .as_array()
                                .is_some_and(|kinds| kinds.iter().any(|kind| kind == "number")))
                    {
                        found.push(here.clone());
                    }
                    floats(inner, &here, found);
                }
            }
            Value::Array(items) => {
                for (index, inner) in items.iter().enumerate() {
                    floats(inner, &format!("{at}/{index}"), found);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn no_stored_value_is_a_float() {
        for document in Document::ALL {
            let schema: Value = serde_json::from_str(&document.render().unwrap()).unwrap();
            let mut found = Vec::new();
            floats(&schema, "", &mut found);
            assert_eq!(found, [] as [&str; 0], "{} allows a float", document.file());
        }
    }

    #[test]
    fn each_schema_is_found_by_its_name() {
        for document in Document::ALL {
            assert_eq!(Document::named(document.name()), Some(document));
            assert_eq!(document.file(), format!("{document}.schema.json"));
        }
        assert_eq!(Document::named("ir"), None);
    }

    #[test]
    fn the_schemas_are_2020_12() {
        for document in Document::ALL {
            let schema = document.schema();
            assert_eq!(
                schema.get("$schema").and_then(Value::as_str),
                Some("https://json-schema.org/draft/2020-12/schema")
            );
        }
    }
}
