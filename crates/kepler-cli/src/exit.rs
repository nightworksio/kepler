//! The codes `kepler` ends with. Each means one thing in every command, so a
//! script tells a refusal from a failure without reading what was said.

use lunarlight_doctor::ExitCodes;

/// The command did what it was asked; the doctor found no failure.
pub(crate) const DONE: u8 = 0;

/// What `kepler doctor` ends with for its report: 1 where a check failed, 0
/// where one only warned, so a warning is read and does not stop a pipeline.
pub(crate) const DOCTOR: ExitCodes = ExitCodes::FAILURES;

/// The command line was not understood.
pub(crate) const USAGE: u8 = 2;

/// `kepler init` found a file in its way, and wrote nothing.
pub(crate) const IN_THE_WAY: u8 = 3;

/// A file could not be read or written, or the output could not be written.
pub(crate) const IO: u8 = 4;

/// The command is planned and not built yet.
pub(crate) const NOT_BUILT: u8 = 5;

/// Every code with what it means, in order, as `--help` lists them.
pub(crate) const MEANINGS: &[(u8, &str)] = &[
    (DONE, "done; the doctor found no failure"),
    (DOCTOR.fail, "the doctor found a failure"),
    (USAGE, "the command line was not understood"),
    (
        IN_THE_WAY,
        "init found a file in its way, and wrote nothing",
    ),
    (IO, "a file could not be read or written"),
    (NOT_BUILT, "the command is not built yet"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_is_distinct_and_listed_in_order() {
        let codes: Vec<u8> = MEANINGS.iter().map(|(code, _)| *code).collect();
        assert_eq!(codes, [0, 1, 2, 3, 4, 5]);
        assert_eq!(DOCTOR.warn, DONE);
    }
}
