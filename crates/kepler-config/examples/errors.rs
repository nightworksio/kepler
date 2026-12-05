//! The generator behind `just errors`: writes the error index of Kepler's
//! codes to stdout, byte for byte what the index test holds `errors.json`
//! and `ERRORS.md` to.
//!
//! Which of the two comes on stdin (`json` or `page`), since argv belongs
//! to the binary (`clippy.toml`). The index is checked against the one
//! published in `errors.json`, so a code is never removed or given to
//! another problem.

#![forbid(unsafe_code)]

use std::error::Error;
use std::io::{Read, Write};

use lunarlight_problem::index::Index;

fn main() -> Result<(), Box<dyn Error>> {
    let mut asked = String::new();
    std::io::stdin().read_to_string(&mut asked)?;
    let published = Index::read(include_str!("../../../errors.json"))?;
    let index = Index::of(kepler_config::codes::CODES).after(&published)?;
    let text = match asked.trim() {
        "json" => index.to_string(),
        "page" => index.page(),
        other => return Err(format!("asked for `{other}`; ask for `json` or `page`").into()),
    };
    std::io::stdout().write_all(text.as_bytes())?;
    Ok(())
}
