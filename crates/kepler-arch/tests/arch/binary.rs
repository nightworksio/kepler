//! The binary the build steps ask: `just wasm` for the core crates.

use std::process::{Command, Output};

fn asked(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kepler-arch"))
        .args(arguments)
        .output()
        .expect("the binary runs")
}

#[test]
fn it_lists_the_core_crates_one_to_a_line() {
    let output = asked(&["core"]);
    assert!(output.status.success());
    let listed = String::from_utf8(output.stdout).expect("the binary writes text");
    assert_eq!(listed, "kepler-model\nkepler-shapes\n");
    assert_eq!(output.stderr, b"");
}

#[test]
fn it_says_how_it_is_used_when_asked_anything_else() {
    for arguments in [&[][..], &["layers"][..]] {
        let output = asked(arguments);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(output.stdout, b"");
        assert_eq!(output.stderr, b"usage: kepler-arch core\n");
    }
}
