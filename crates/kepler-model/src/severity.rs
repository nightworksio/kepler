//! How much a finding matters (SPEC 2.1).

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How much a finding matters, least first, so `max` is the worst.
///
/// Which drift or signal gets which severity by default is SPEC 2.1's
/// table; classifying is `kepler-shapes`'s and `kepler-signals`'s, since
/// some rows depend on more than the drift (whether a consumer reads the
/// field, how far off a `Sunset` date is).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Worth knowing; nothing breaks.
    Info,
    /// Something was added; nothing that worked stops working.
    Additive,
    /// Something may break: an exhaustive match, a parser of a format.
    Risky,
    /// Something that worked stops working.
    Breaking,
}

impl Severity {
    /// Every severity, least first.
    pub const ALL: [Self; 4] = [Self::Info, Self::Additive, Self::Risky, Self::Breaking];

    /// The severity as it is written, e.g. `breaking`: also its issue label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Additive => "additive",
            Self::Risky => "risky",
            Self::Breaking => "breaking",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaking_is_the_worst_and_each_is_written_as_spelled() {
        assert_eq!(Severity::ALL.iter().max(), Some(&Severity::Breaking));
        assert!(Severity::Info < Severity::Additive);
        assert!(Severity::Additive < Severity::Risky);
        assert!(Severity::Risky < Severity::Breaking);
        for severity in Severity::ALL {
            assert_eq!(
                serde_json::to_string(&severity).unwrap(),
                format!("\"{severity}\"")
            );
        }
    }
}
