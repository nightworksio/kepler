//! The ledger of AGENTS.md's rules: every rule is held by a test or a CI
//! step, and CONTRIBUTING.md says which.
//!
//! [`check`] reads the numbered rules under AGENTS.md's "The rules you cannot
//! break" and the table under CONTRIBUTING.md's "The rules a change is held
//! to", and names every rule without a row, every row without a rule, every
//! row whose rule no longer says what the row quotes, and every row that
//! names nothing holding it. A rule added to AGENTS.md therefore fails the
//! suite until its row says what enforces it; the part of a rule only a later
//! package can test is written in the row's last column, with that package.

/// The heading AGENTS.md lists its rules under.
pub const RULES_HEADING: &str = "## The rules you cannot break";

/// The heading CONTRIBUTING.md holds the ledger under.
pub const LEDGER_HEADING: &str = "## The rules a change is held to";

/// One row of the ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The rule's number in AGENTS.md.
    pub rule: u32,
    /// Words of the rule, quoted from AGENTS.md.
    pub says: String,
    /// The tests and CI steps that hold it today.
    pub held_by: String,
}

/// The lines under `heading`, up to the next heading of the same level.
fn section<'a>(text: &'a str, heading: &str) -> Vec<&'a str> {
    text.lines()
        .skip_while(|line| line.trim_end() != heading)
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .collect()
}

/// The numbered rules of AGENTS.md, each with its whole text on one line
/// and without emphasis.
#[must_use]
pub fn rules(agents: &str) -> Vec<(u32, String)> {
    let mut found: Vec<(u32, String)> = Vec::new();
    for line in section(agents, RULES_HEADING) {
        let numbered = line
            .split_once(". ")
            .and_then(|(number, rest)| Some((number.parse::<u32>().ok()?, rest)));
        if let Some((number, rest)) = numbered {
            found.push((number, rest.trim().to_owned()));
        } else if let Some((_, text)) = found.last_mut()
            && line.starts_with(' ')
            && !line.trim().is_empty()
        {
            text.push(' ');
            text.push_str(line.trim());
        }
    }
    for (_, text) in &mut found {
        *text = text.replace("**", "");
    }
    found
}

/// The rows of CONTRIBUTING.md's ledger: every table row whose first cell
/// is a number.
#[must_use]
pub fn rows(contributing: &str) -> Vec<Row> {
    section(contributing, LEDGER_HEADING)
        .into_iter()
        .filter_map(|line| {
            let cells: Vec<&str> = line
                .trim()
                .strip_prefix('|')?
                .strip_suffix('|')?
                .split('|')
                .map(str::trim)
                .collect();
            let [rule, says, held_by, ..] = cells.as_slice() else {
                return None;
            };
            Some(Row {
                rule: rule.parse().ok()?,
                says: (*says).to_owned(),
                held_by: (*held_by).to_owned(),
            })
        })
        .collect()
}

/// Every way the ledger and the rules disagree, one sentence each.
#[must_use]
pub fn check(agents: &str, contributing: &str) -> Vec<String> {
    let (rules, rows) = (rules(agents), rows(contributing));
    let mut found = Vec::new();
    if rules.is_empty() {
        found.push(format!(
            "AGENTS.md lists no numbered rule under `{RULES_HEADING}`"
        ));
    }
    for (number, text) in &rules {
        let matching: Vec<&Row> = rows.iter().filter(|row| row.rule == *number).collect();
        match matching.as_slice() {
            [] => found.push(format!(
                "AGENTS.md rule {number} has no row in CONTRIBUTING.md's ledger; add one naming the test or CI step that fails when it is broken"
            )),
            [row] => {
                if !text.contains(&row.says) {
                    found.push(format!(
                        "CONTRIBUTING.md's row for rule {number} quotes `{}`, which the rule no longer says; read the rule again and say what holds it now",
                        row.says
                    ));
                }
                if row.held_by.is_empty() || row.held_by == "—" {
                    found.push(format!(
                        "CONTRIBUTING.md's row for rule {number} names nothing that holds it; every rule is held by a test or a CI step"
                    ));
                }
            }
            _ => found.push(format!(
                "AGENTS.md rule {number} has more than one row in CONTRIBUTING.md's ledger"
            )),
        }
    }
    for row in &rows {
        if !rules.iter().any(|(number, _)| *number == row.rule) {
            found.push(format!(
                "CONTRIBUTING.md's ledger has a row for rule {}, which AGENTS.md does not list",
                row.rule
            ));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{check, rows, rules};

    const AGENTS: &str = "# A\n\n## The rules you cannot break\n\n1. **Nothing leaks.** Every exchange\n   is scrubbed.\n2. No `unsafe`.\n\n## Next\n\n3. Not a rule.\n";
    const LEDGER: &str = "## The rules a change is held to\n\n| # | Rule | Held by | Still to come |\n|---|------|---------|---------------|\n| 1 | Every exchange is scrubbed | the source rule | S1.3 |\n| 2 | No `unsafe` | the lints | |\n\n## Next\n";

    #[test]
    fn the_rules_are_read_with_their_continuation_lines() {
        assert_eq!(
            rules(AGENTS),
            [
                (1, "Nothing leaks. Every exchange is scrubbed.".to_owned()),
                (2, "No `unsafe`.".to_owned())
            ]
        );
    }

    #[test]
    fn the_rows_are_read_from_the_table() {
        let read = rows(LEDGER);
        assert_eq!(read.len(), 2);
        assert_eq!(read[1].says, "No `unsafe`");
        assert_eq!(read[1].held_by, "the lints");
    }

    #[test]
    fn a_ledger_that_holds_every_rule_agrees() {
        assert_eq!(check(AGENTS, LEDGER), Vec::<String>::new());
    }

    #[test]
    fn a_new_rule_without_a_row_is_named() {
        let agents = AGENTS.replace("2. No `unsafe`.\n", "2. No `unsafe`.\n3. Be kind.\n");
        assert_eq!(
            check(&agents, LEDGER),
            [
                "AGENTS.md rule 3 has no row in CONTRIBUTING.md's ledger; add one naming the test or CI step that fails when it is broken"
            ]
        );
    }

    #[test]
    fn a_rule_that_changed_and_a_row_that_holds_nothing_are_named() {
        let agents = AGENTS.replace("is scrubbed", "is kept");
        let ledger = LEDGER.replace("the lints", "");
        let found = check(&agents, &ledger);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains("no longer says"));
        assert!(found[1].contains("names nothing that holds it"));
    }

    #[test]
    fn a_row_for_a_rule_that_is_gone_is_named() {
        let agents = AGENTS.replace("2. No `unsafe`.\n", "");
        assert_eq!(
            check(&agents, LEDGER),
            ["CONTRIBUTING.md's ledger has a row for rule 2, which AGENTS.md does not list"]
        );
    }
}
