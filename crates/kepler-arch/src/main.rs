//! Tooling, outside the layers: prints the crate lists the build steps need,
//! from the one table that places every crate.
//!
//! `just wasm` and the CI job build every core crate for wasm32. Both ask
//! here, so a crate that moves in the table moves in every step that reads
//! it.

#![forbid(unsafe_code)]

use std::io::Write;
use std::process::ExitCode;

use kepler_arch::table;

fn main() -> ExitCode {
    // `args_os`, because `args` panics on an argument that is not Unicode.
    let asked = std::env::args_os().nth(1);
    if asked.as_ref().and_then(|argument| argument.to_str()) != Some("core") {
        // Nothing is left to do when the usage itself cannot be written.
        let _ = std::io::stderr().write_all(b"usage: kepler-arch core\n");
        return ExitCode::from(2);
    }
    let mut out = std::io::stdout().lock();
    let written = table::core_crates().try_for_each(|name| writeln!(out, "{name}"));
    // A list that was cut short is no list: the step that asked fails.
    ExitCode::from(u8::from(written.is_err()))
}
