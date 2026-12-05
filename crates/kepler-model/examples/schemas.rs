//! The generator behind `just schemas`: writes one published schema to
//! stdout, byte for byte what `kepler_model::schema::Document::render`
//! gives and what the schema test holds `schemas/` to.
//!
//! The schema's short name (`shape`, `finding`, `run`) comes on stdin,
//! since argv belongs to the binary (`clippy.toml`). Given nothing, it
//! lists the names, one per line, so the recipe never repeats the list.

#![forbid(unsafe_code)]

use std::error::Error;
use std::io::{Read, Write};

use kepler_model::schema::Document;

fn main() -> Result<(), Box<dyn Error>> {
    let mut asked = String::new();
    std::io::stdin().read_to_string(&mut asked)?;
    let asked = asked.trim();
    let text = if asked.is_empty() {
        let names: Vec<&str> = Document::ALL
            .iter()
            .map(|document| document.name())
            .collect();
        names.join("\n") + "\n"
    } else {
        Document::named(asked)
            .ok_or_else(|| format!("no published schema is named `{asked}`"))?
            .render()?
    };
    std::io::stdout().write_all(text.as_bytes())?;
    Ok(())
}
