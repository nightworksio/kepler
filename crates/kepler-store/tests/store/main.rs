//! The store on a real disk: every file where SPEC 3.8 puts it, the same
//! value written as the same bytes (AGENTS.md rule 3), and nothing written
//! that holds a secret (rule 1).

#[cfg(test)]
mod on_disk;
