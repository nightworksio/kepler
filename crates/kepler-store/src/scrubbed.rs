//! A cassette that went through redaction and passed the leak gate: the
//! only kind the store writes (AGENTS.md rule 1).

use lunarlight_cassette::{Cassette, Refused, Scrub};

/// A cassette that `lunarlight-cassette`'s [`Scrub`] redacted and whose leak
/// gate it passed.
///
/// [`Scrubbed::gate`] is the only way to make one: it has no other
/// constructor, no public field, and it is not read from a file. So a
/// cassette that reaches [`Store::write_cassette`](crate::Store::write_cassette)
/// has been through the gate, which the type checker holds, not a review.
///
/// What the gate does is `Scrub::scrubbed`'s: it removes what
/// `lunarlight-redact`'s rules, the headers that carry credentials and the
/// secrets it knows of remove, and then refuses the cassette while a known
/// secret is still in it in any spelling it reads (JSON, URLs, XML, Base64,
/// hexadecimal). Hand it every secret the run holds, with
/// [`Scrub::knowing`]. A recording already scrubbed by a `Recorder` passes
/// again unchanged, since scrubbing twice is scrubbing once.
///
/// ```
/// use kepler_store::Scrubbed;
/// use lunarlight_cassette::{Cassette, Scrub};
///
/// let recorded = Cassette::default();
/// let scrubbed = Scrubbed::gate(&Scrub::default(), &recorded)?;
/// # Ok::<(), lunarlight_cassette::Refused>(())
/// ```
///
/// A cassette that did not go through the gate is not one:
///
/// ```compile_fail
/// use kepler_store::Scrubbed;
/// use lunarlight_cassette::Cassette;
///
/// let recorded = Cassette::default();
/// let scrubbed = Scrubbed(recorded);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scrubbed(Cassette);

impl Scrubbed {
    /// `cassette`, scrubbed by `scrub` and through its leak gate.
    ///
    /// # Errors
    ///
    /// [`Refused`] when a credential is still in it after scrubbing, which
    /// it names by place and never by value, or when the rules of `scrub`
    /// cannot be built.
    pub fn gate(scrub: &Scrub, cassette: &Cassette) -> Result<Self, Refused> {
        scrub.scrubbed(cassette).map(Self)
    }

    /// The scrubbed cassette.
    #[must_use]
    pub const fn cassette(&self) -> &Cassette {
        &self.0
    }

    pub(crate) fn into_cassette(self) -> Cassette {
        self.0
    }
}
