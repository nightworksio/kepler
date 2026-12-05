use std::path::{Path, PathBuf};

use super::{Rule, forbids_unsafe, judge, scan};

fn rules(text: &str) -> Vec<(usize, Rule)> {
    scan("a.rs", text)
        .findings
        .into_iter()
        .map(|finding| (finding.line, finding.rule))
        .collect()
}

#[test]
fn clean_code_is_found_clean() {
    let text = "//! A crate.\n#![forbid(unsafe_code)]\n\n/// Adds.\npub fn add(a: u8, b: u8) -> Option<u8> {\n    a.checked_add(b)\n}\n";
    assert_eq!(rules(text), Vec::new());
}

#[test]
fn each_way_of_stopping_the_process_is_found_on_its_line() {
    let text = "fn f(x: Option<u8>) -> u8 {\n    let a = x.unwrap();\n    let b = x.expect(\"b\");\n    if a > b { panic!(\"no\") }\n    todo!()\n}\n";
    assert_eq!(
        rules(text),
        [
            (2, Rule::Stops),
            (3, Rule::Stops),
            (4, Rule::Stops),
            (5, Rule::Stops)
        ]
    );
}

#[test]
fn a_mention_in_a_comment_or_a_string_is_not_a_call() {
    let text = "// x.unwrap() would panic!(\"here\")\nfn f() -> &'static str { \"unwrap() unsafe\" }\nfn g(x: Option<u8>) -> u8 { x.unwrap_or_default() }\n";
    assert_eq!(rules(text), Vec::new());
}

#[test]
fn stopping_is_allowed_in_test_code_and_nothing_else_is() {
    let text = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() { Some(1).unwrap(); }\n    #[allow(dead_code)]\n    fn u() {}\n}\n";
    assert_eq!(rules(text), [(5, Rule::Suppressed)]);
}

#[test]
fn cfg_any_test_is_not_test_code() {
    let text = "#[cfg(any(test, feature = \"x\"))]\nfn f() { Some(1).unwrap(); }\n";
    assert_eq!(rules(text), [(2, Rule::Stops)]);
}

#[test]
fn every_spelling_of_a_suppression_is_found() {
    let text = "#[allow(dead_code)]\nfn a() {}\n#[expect(unused)]\nfn b() {}\n#[cfg_attr(test, allow(unused))]\nfn c() {}\n#![allow(clippy::pedantic)]\n";
    assert_eq!(
        rules(text),
        [
            (1, Rule::Suppressed),
            (3, Rule::Suppressed),
            (5, Rule::Suppressed),
            (7, Rule::Suppressed)
        ]
    );
}

#[test]
fn unsafe_is_found_wherever_it_is_written() {
    let text = "fn f() {\n    unsafe { core::hint::unreachable_unchecked() }\n}\nunsafe fn g() {}\nunsafe impl Send for X {}\n";
    assert_eq!(
        rules(text),
        [(2, Rule::Unsafe), (4, Rule::Unsafe), (5, Rule::Unsafe)]
    );
}

#[test]
fn a_crate_root_forbids_unsafe_only_with_the_inner_attribute() {
    assert!(forbids_unsafe("//! A.\n#![forbid(unsafe_code)]\n"));
    assert!(forbids_unsafe("#![forbid(missing_docs, unsafe_code)]\n"));
    assert!(!forbids_unsafe("//! A.\n#![deny(unsafe_code)]\n"));
    assert!(!forbids_unsafe("#[forbid(unsafe_code)]\nfn f() {}\n"));
    assert!(!forbids_unsafe("// #![forbid(unsafe_code)]\n"));
}

#[test]
fn a_derive_over_a_credential_is_a_leak_unless_it_is_a_secret() {
    let text = "#[derive(Debug, serde::Serialize)]\nstruct Probe {\n    url: String,\n    api_key: String,\n    token: Option<Secret<String>>,\n    bearer_token: Vec<u8>,\n}\n#[derive(Clone)]\nstruct Quiet { password: String }\n";
    assert_eq!(rules(text), [(4, Rule::Leak), (6, Rule::Leak)]);
}

#[test]
fn a_field_that_holds_a_secret_name_is_not_a_leak() {
    let text = "#[derive(Debug, serde::Serialize)]\nenum Auth {\n    Bearer { secret: SecretName },\n    Basic { secret: String },\n}\n";
    assert_eq!(rules(text), [(4, Rule::Leak)]);
}

#[test]
fn a_derive_over_an_enum_variant_with_a_credential_is_a_leak() {
    let text = "#[derive(Debug)]\nenum Auth {\n    Bearer { token: String },\n    None,\n}\n";
    assert_eq!(rules(text), [(3, Rule::Leak)]);
}

#[test]
fn text_that_is_not_rust_is_named_unreadable() {
    assert_eq!(rules("fn f( {"), [(1, Rule::Unreadable)]);
}

#[test]
fn a_test_module_in_a_file_of_its_own_is_test_code() {
    let files = vec![
        (
            PathBuf::from("/w/src/lib.rs"),
            "#[cfg(test)]\nmod tests;\nfn f() {}\n".to_owned(),
        ),
        (
            PathBuf::from("/w/src/tests.rs"),
            "fn t() { Some(1).unwrap(); }\n".to_owned(),
        ),
        (
            PathBuf::from("/w/src/tests/deeper.rs"),
            "fn t() { Some(1).expect(\"x\"); }\n".to_owned(),
        ),
        (
            PathBuf::from("/w/src/shipped.rs"),
            "fn s() { Some(1).unwrap(); }\n".to_owned(),
        ),
    ];
    let label = |path: &Path| path.display().to_string();
    let found = judge(&files, &label);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].file, "/w/src/shipped.rs");
}
