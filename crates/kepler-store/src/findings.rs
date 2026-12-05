//! `findings.json`: every finding by its id, so a repeat is never reported
//! again (SPEC 3.7).

use std::collections::BTreeMap;
use std::fmt;

use kepler_model::{CloseReason, Finding, FindingId, FindingState};
use serde::{Deserialize, Serialize};

/// Every finding the store holds, by id: the open ones, and the closed ones
/// with the reason each closed.
///
/// Written as one JSON object from id to finding, in the order of the ids.
/// A closed finding stays, so the pull request that closes it shows why,
/// and so one that comes back is told apart from one never seen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Findings(BTreeMap<FindingId, Finding>);

/// What [`Findings::record`] made of a finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    /// It was never seen: report it.
    New,
    /// It had closed for this reason, and is seen again: report it again.
    Reopened(CloseReason),
    /// It is open already, and was reported when it opened: do not report
    /// it again. Its severity and consumers are brought up to date.
    AlreadyOpen,
}

impl Recorded {
    /// Whether the finding is to be reported: it is new, or came back.
    #[must_use]
    pub const fn is_reported(self) -> bool {
        !matches!(self, Self::AlreadyOpen)
    }
}

/// What [`Findings::close`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closing {
    /// It was open, and is closed now, for the reason given.
    Closed,
    /// It had closed already, for this reason, which is kept.
    AlreadyClosed(CloseReason),
    /// No finding has the id.
    Unknown,
}

/// A finding whose id is not the one its vendor and cause give, which no
/// finding made by `Finding::open` is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WrongId {
    /// The id it carries.
    pub carried: FindingId,
    /// The id its vendor and cause give.
    pub expected: FindingId,
}

impl fmt::Display for WrongId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the finding carries the id {}, and its vendor and cause give {}; make it with Finding::open",
            self.carried, self.expected
        )
    }
}

impl std::error::Error for WrongId {}

impl Findings {
    /// Records `finding` as seen in this run, and says whether it is to be
    /// reported.
    ///
    /// A finding not held, or held as closed, is held open from now on. One
    /// held open keeps its id and is not reported again; it takes the
    /// severity and the consumers of `finding`, which the configuration may
    /// have changed.
    ///
    /// # Errors
    ///
    /// [`WrongId`] when the finding's id is not the one its vendor and
    /// cause give.
    pub fn record(&mut self, finding: Finding) -> Result<Recorded, WrongId> {
        let expected = FindingId::for_cause(&finding.vendor, &finding.cause);
        if finding.id != expected {
            return Err(WrongId {
                carried: finding.id,
                expected,
            });
        }
        let finding = Finding {
            state: FindingState::Open,
            ..finding
        };
        let recorded = match self.0.get_mut(&finding.id) {
            None => Recorded::New,
            Some(held) => match held.state {
                FindingState::Closed(reason) => Recorded::Reopened(reason),
                FindingState::Open => {
                    held.severity = finding.severity;
                    held.consumers = finding.consumers;
                    return Ok(Recorded::AlreadyOpen);
                }
            },
        };
        self.0.insert(finding.id.clone(), finding);
        Ok(recorded)
    }

    /// Closes the open finding `id` for `reason`: its drift is no longer
    /// seen, or the pull request that accepts it merged (SPEC 3.7).
    pub fn close(&mut self, id: &FindingId, reason: CloseReason) -> Closing {
        match self.0.get_mut(id) {
            None => Closing::Unknown,
            Some(held) => match held.state {
                FindingState::Closed(kept) => Closing::AlreadyClosed(kept),
                FindingState::Open => {
                    held.state = FindingState::Closed(reason);
                    Closing::Closed
                }
            },
        }
    }

    /// The finding `id`, open or closed.
    #[must_use]
    pub fn get(&self, id: &FindingId) -> Option<&Finding> {
        self.0.get(id)
    }

    /// The open findings, in the order of their ids.
    pub fn open(&self) -> impl Iterator<Item = &Finding> {
        self.0
            .values()
            .filter(|finding| finding.state == FindingState::Open)
    }

    /// Every finding, open and closed, in the order of their ids.
    pub fn iter(&self) -> impl Iterator<Item = &Finding> {
        self.0.values()
    }

    /// How many findings it holds, open and closed.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether it holds none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The first entry whose key is not its finding's id, or whose id is
    /// not the one its vendor and cause give: what a file edited by hand
    /// may hold.
    pub(crate) fn misfiled(&self) -> Option<&FindingId> {
        self.0
            .iter()
            .find(|(key, finding)| **key != finding.id || !finding.id_holds())
            .map(|(key, _)| key)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use kepler_model::{Cause, Severity, Signal, VendorId};

    use super::*;

    fn sunset(date: &str) -> Finding {
        let signal = Signal::Sunset {
            endpoint: "GET /payments".parse().unwrap(),
            date: date.parse().unwrap(),
            link: None,
            exchange: None,
        };
        Finding::open(
            VendorId::new("mollie").unwrap(),
            Severity::Breaking,
            Cause::Signal(signal),
            BTreeSet::new(),
        )
    }

    #[test]
    fn a_finding_is_reported_once_however_often_it_is_seen() {
        let mut findings = Findings::default();
        let finding = sunset("2027-01-01T00:00:00Z");
        assert_eq!(findings.record(finding.clone()), Ok(Recorded::New));
        assert_eq!(findings.record(finding.clone()), Ok(Recorded::AlreadyOpen));
        assert_eq!(findings.record(finding.clone()), Ok(Recorded::AlreadyOpen));
        assert!(!Recorded::AlreadyOpen.is_reported());
        assert_eq!(findings.open().count(), 1);
        let other = sunset("2027-02-01T00:00:00Z");
        assert_eq!(
            findings.record(other),
            Ok(Recorded::New),
            "another date, another id"
        );
        assert_eq!(findings.len(), 2);
    }

    #[test]
    fn a_repeat_brings_severity_up_to_date_without_being_reported() {
        let mut findings = Findings::default();
        let finding = sunset("2027-01-01T00:00:00Z");
        findings.record(finding.clone()).unwrap();
        let milder = Finding {
            severity: Severity::Risky,
            ..finding.clone()
        };
        assert_eq!(findings.record(milder), Ok(Recorded::AlreadyOpen));
        assert_eq!(findings.get(&finding.id).unwrap().severity, Severity::Risky);
    }

    #[test]
    fn a_closed_finding_keeps_its_reason_and_is_reported_again_when_it_returns() {
        let mut findings = Findings::default();
        let finding = sunset("2027-01-01T00:00:00Z");
        findings.record(finding.clone()).unwrap();
        assert_eq!(
            findings.close(&finding.id, CloseReason::Disappeared),
            Closing::Closed
        );
        assert_eq!(
            findings.get(&finding.id).unwrap().state,
            FindingState::Closed(CloseReason::Disappeared)
        );
        assert_eq!(findings.open().count(), 0);
        assert_eq!(
            findings.close(&finding.id, CloseReason::Accepted),
            Closing::AlreadyClosed(CloseReason::Disappeared),
            "the first reason is kept"
        );
        assert_eq!(
            findings.record(finding.clone()),
            Ok(Recorded::Reopened(CloseReason::Disappeared))
        );
        assert!(Recorded::Reopened(CloseReason::Disappeared).is_reported());
        assert_eq!(findings.get(&finding.id).unwrap().state, FindingState::Open);
    }

    #[test]
    fn an_unknown_id_is_not_closed() {
        let mut findings = Findings::default();
        let id = sunset("2027-01-01T00:00:00Z").id;
        assert_eq!(findings.close(&id, CloseReason::Accepted), Closing::Unknown);
        assert!(findings.is_empty());
    }

    #[test]
    fn a_finding_whose_id_its_cause_does_not_give_is_refused() {
        let mut findings = Findings::default();
        let mut finding = sunset("2027-01-01T00:00:00Z");
        let expected = finding.id.clone();
        finding.id = FindingId::new("0000000000000000").unwrap();
        let refused = findings.record(finding).unwrap_err();
        assert_eq!(refused.expected, expected);
        assert!(findings.is_empty());
    }

    #[test]
    fn a_finding_recorded_as_closed_is_held_open() {
        let mut findings = Findings::default();
        let mut finding = sunset("2027-01-01T00:00:00Z");
        finding.state = FindingState::Closed(CloseReason::Accepted);
        assert_eq!(findings.record(finding.clone()), Ok(Recorded::New));
        assert_eq!(findings.get(&finding.id).unwrap().state, FindingState::Open);
    }
}
