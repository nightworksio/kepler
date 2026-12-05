//! Where in `kepler.toml` something is, and the errors that say so.

use std::error::Error;
use std::fmt;
use std::ops::Range;

use lunarlight_doctor::{Finding, Location, Status};
use lunarlight_problem::Problem;

/// A line and a column of `kepler.toml`, both counted from one, as an
/// editor shows them. The column counts characters, not bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    line: u32,
    column: u32,
}

impl Place {
    /// The place at `line` and `column`, both counted from one.
    #[must_use]
    pub const fn new(line: u32, column: u32) -> Self {
        Self { line, column }
    }

    /// The line, counted from one.
    #[must_use]
    pub const fn line(self) -> u32 {
        self.line
    }

    /// The column, counted from one, in characters.
    #[must_use]
    pub const fn column(self) -> u32 {
        self.column
    }

    /// The place as a doctor's location in `file`.
    #[must_use]
    pub fn location(self, file: &str) -> Location {
        Location::at_column(file, self.line, self.column)
    }
}

impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// The text of a file, for turning a byte offset into a [`Place`].
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lines<'a> {
    text: &'a str,
}

impl<'a> Lines<'a> {
    pub(crate) const fn of(text: &'a str) -> Self {
        Self { text }
    }

    /// The place of the byte at `offset`, or of the end of the text where
    /// the offset is past it. An offset inside a character is taken as that
    /// character's.
    pub(crate) fn place(self, offset: usize) -> Place {
        let mut end = offset.min(self.text.len());
        while !self.text.is_char_boundary(end) {
            end -= 1;
        }
        let before = self.text.get(..end).unwrap_or_default();
        let start = before.rfind('\n').map_or(0, |newline| newline + 1);
        let line = before.matches('\n').count() + 1;
        let column = before.get(start..).unwrap_or_default().chars().count() + 1;
        Place::new(saturated(line), saturated(column))
    }

    /// The place a span starts at.
    pub(crate) fn start(self, span: &Range<usize>) -> Place {
        self.place(span.start)
    }
}

fn saturated(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// One thing wrong with `kepler.toml`: the problem, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    problem: Problem,
    file: String,
    place: Place,
}

impl ConfigError {
    pub(crate) fn new(problem: Problem, file: &str, place: Place) -> Self {
        Self {
            problem,
            file: file.to_owned(),
            place,
        }
    }

    /// What is wrong, what it means and what to do, under its code.
    #[must_use]
    pub const fn problem(&self) -> &Problem {
        &self.problem
    }

    /// The file, as it was named when it was read.
    #[must_use]
    pub fn file(&self) -> &str {
        &self.file
    }

    /// Where in the file.
    #[must_use]
    pub const fn place(&self) -> Place {
        self.place
    }

    /// The error as a doctor's finding: it fails, at its place.
    #[must_use]
    pub fn finding(&self) -> Finding {
        Finding::from_problem(Status::Fail, &self.problem).at(self.place.location(&self.file))
    }
}

/// `kepler.toml:4:7: KEPLER-C003: what happened. What to do.`, as a
/// compiler writes an error and an editor opens one.
impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: {}: {} {}",
            self.file,
            self.place,
            self.problem.code(),
            self.problem.what(),
            self.problem.todo()
        )
    }
}

impl Error for ConfigError {}

/// Everything wrong with a `kepler.toml`, in the order of the file. Never
/// empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid {
    errors: Vec<ConfigError>,
}

impl Invalid {
    /// The errors, sorted by place. `None` when there are none.
    pub(crate) fn of(mut errors: Vec<ConfigError>) -> Option<Self> {
        errors.sort_by_key(ConfigError::place);
        (!errors.is_empty()).then_some(Self { errors })
    }

    /// One error alone.
    pub(crate) fn one(error: ConfigError) -> Self {
        Self {
            errors: vec![error],
        }
    }

    /// Every error, in the order of the file.
    #[must_use]
    pub fn errors(&self) -> &[ConfigError] {
        &self.errors
    }
}

/// One error to a line.
impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, error) in self.errors.iter().enumerate() {
            if at > 0 {
                f.write_str("\n")?;
            }
            write!(f, "{error}")?;
        }
        Ok(())
    }
}

impl Error for Invalid {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offset_is_a_line_and_a_column_from_one() {
        let lines = Lines::of("a = 1\nbé = 2\n");
        assert_eq!(lines.place(0), Place::new(1, 1));
        assert_eq!(lines.place(4), Place::new(1, 5));
        assert_eq!(lines.place(6), Place::new(2, 1));
        // `é` is two bytes and one column.
        assert_eq!(lines.place(9), Place::new(2, 3));
        // Inside `é`: the character's own column.
        assert_eq!(lines.place(8), Place::new(2, 2));
        assert_eq!(lines.place(99), Place::new(3, 1));
    }
}
