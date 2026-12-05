use std::process::{Command, Output};

fn kepler(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kepler"))
        .args(arguments)
        .output()
        .expect("the binary runs")
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("the binary writes text")
}

#[test]
fn version_prints_the_name_and_the_version() {
    let output = kepler(&["--version"]);
    assert!(output.status.success());
    assert_eq!(
        text(&output.stdout),
        format!("kepler {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(output.stderr, b"");
}

#[test]
fn help_prints_the_usage_and_the_planned_commands() {
    for arguments in [&[][..], &["--help"]] {
        let output = kepler(arguments);
        assert!(output.status.success());
        let said = text(&output.stdout);
        assert!(said.contains("Usage: kepler"));
        assert!(said.contains("watch"));
        assert_eq!(output.stderr, b"");
    }
}

#[test]
fn an_unknown_command_fails_with_a_usage_error() {
    let output = kepler(&["watch"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, b"");
    assert!(text(&output.stderr).starts_with("kepler: `watch` is not a command yet"));
}
