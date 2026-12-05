//! A valid `kepler.toml`, in the vocabulary of `kepler-model`.
//!
//! Every value here has passed validation: an id is unique, a probe names a
//! surface and an endpoint of its own vendor and writes nothing it may not
//! (AGENTS.md rule 2), every URL and glob is well-formed. Each part that a
//! later check reports on keeps its [`Place`] in the file.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZeroU64;
use std::str::FromStr;
use std::time::Duration;

use kepler_model::{
    Consumer, Endpoint, Environment, SignalSource, Surface, SurfaceId, Vendor, VendorId,
    WatchedEndpoint,
};
use lunarlight_doctor::Location;
use lunarlight_egress::Policy;

use crate::cron;
use crate::place::Place;

/// A valid `kepler.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub(crate) file: String,
    /// The `[kepler]` table.
    pub settings: Settings,
    /// Each `[[vendor]]`, in the order of the file.
    pub vendors: Vec<VendorConfig>,
    /// Each `[[consumer]]`, in the order of the file.
    pub consumers: Vec<ConsumerConfig>,
    /// Each `[[import]]`, in the order of the file.
    pub imports: Vec<Import>,
}

impl Config {
    /// The file, as it was named when it was read: what every location of
    /// a finding about it names.
    #[must_use]
    pub fn file(&self) -> &str {
        &self.file
    }

    /// `place` as a location in the file.
    #[must_use]
    pub fn location(&self, place: Place) -> Location {
        place.location(&self.file)
    }

    /// The vendor whose id is `id`.
    #[must_use]
    pub fn vendor(&self, id: &VendorId) -> Option<&VendorConfig> {
        self.vendors.iter().find(|vendor| &vendor.id == id)
    }
}

/// The `[kepler]` table. Both settings have a default, and so does the
/// table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Where shapes, cassettes and cursors live: a relative path, `.kepler`
    /// unless the file says otherwise.
    pub store: String,
    /// When the Action template runs, `0 5 * * *` unless the file says
    /// otherwise.
    pub schedule: Schedule,
}

impl Settings {
    /// The store's path where the file names none.
    pub const STORE: &'static str = ".kepler";
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            store: Self::STORE.to_owned(),
            schedule: Schedule::default(),
        }
    }
}

/// A cron expression of five fields (minute, hour, day of the month, month,
/// day of the week), as a GitHub Actions `schedule` takes one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Schedule(String);

impl Schedule {
    /// The schedule where the file names none: daily at 05:00 UTC.
    pub const DAILY: &'static str = "0 5 * * *";

    /// The expression, as it was written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for Schedule {
    fn default() -> Self {
        Self(Self::DAILY.to_owned())
    }
}

impl FromStr for Schedule {
    type Err = String;

    /// Reads an expression; the error says which field is wrong and why.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        cron::check(text).map(|()| Self(text.to_owned()))
    }
}

impl fmt::Display for Schedule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One `[[vendor]]`: the vendor of `kepler-model`, with what only the
/// configuration says of it (its probes, and which surfaces are internal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorConfig {
    /// The vendor's id.
    pub id: VendorId,
    /// The vendor's documentation.
    pub docs: Option<String>,
    /// Each `[[vendor.surface]]`.
    pub surfaces: Vec<SurfaceConfig>,
    /// Each `[[vendor.endpoint]]`.
    pub endpoints: Vec<WatchedEndpoint>,
    /// Each `[[vendor.probe]]`.
    pub probes: Vec<Probe>,
    /// Each `[[vendor.signal]]`.
    pub signals: Vec<SignalSource>,
    /// Where its `id` is.
    pub place: Place,
}

impl VendorConfig {
    /// The vendor, as `kepler-model` and every later crate speak of it.
    #[must_use]
    pub fn vendor(&self) -> Vendor {
        Vendor {
            id: self.id.clone(),
            docs: self.docs.clone(),
            surfaces: self
                .surfaces
                .iter()
                .map(|surface| surface.surface.clone())
                .collect(),
            endpoints: self.endpoints.clone(),
            signals: self.signals.clone(),
        }
    }

    /// The surface whose id is `id`.
    #[must_use]
    pub fn surface(&self, id: &SurfaceId) -> Option<&SurfaceConfig> {
        self.surfaces
            .iter()
            .find(|surface| &surface.surface.id == id)
    }

    /// The probes aimed at the surface `id`.
    pub fn probes_of<'a>(&'a self, id: &'a SurfaceId) -> impl Iterator<Item = &'a Probe> {
        self.probes.iter().filter(move |probe| &probe.surface == id)
    }
}

/// One `[[vendor.surface]]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceConfig {
    /// The surface, as `kepler-model` speaks of it.
    pub surface: Surface,
    /// Whether the surface is on the network Kepler runs in (a local
    /// Sonarr, say), so a request to it may reach an internal address.
    /// `false` unless the file says `internal = true`.
    pub internal: bool,
    /// Where its `id` is.
    pub place: Place,
    /// Where the name of its secret is, when it authenticates.
    pub auth_place: Option<Place>,
}

impl SurfaceConfig {
    /// The egress policy every request to the surface is held to: the
    /// internet alone ([`Policy::STANDARD`]), or anywhere when the surface
    /// is `internal`.
    #[must_use]
    pub fn policy(&self) -> Policy {
        if self.internal {
            Policy::STANDARD.internal_allowed()
        } else {
            Policy::STANDARD
        }
    }

    /// Whether the surface is a sandbox, the one kind a mutating probe may
    /// be aimed at.
    #[must_use]
    pub fn is_sandbox(&self) -> bool {
        self.surface.environment == Environment::Sandbox
    }
}

/// One `[[vendor.probe]]`: a request Kepler makes itself on a schedule.
///
/// It is read-only unless `mutating` is set, and `mutating` is set only on
/// a probe aimed at a sandbox (AGENTS.md rule 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// The surface it is sent to, one of its vendor's.
    pub surface: SurfaceId,
    /// The endpoint it asks, one its vendor declares.
    pub endpoint: Endpoint,
    /// A value for each parameter of the endpoint's path template, and no
    /// other, by name.
    pub params: BTreeMap<String, String>,
    /// The query, by name.
    pub query: BTreeMap<String, String>,
    /// How often it is made at most. Every run, where the file says nothing.
    pub every: Option<Every>,
    /// Whether it may write: only on a sandbox surface.
    pub mutating: bool,
    /// Where its `endpoint` is.
    pub place: Place,
}

/// An interval: a whole number and a unit, `30m`, `6h`, `1d`, `1w`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Every {
    seconds: NonZeroU64,
}

impl Every {
    /// The units, each with its length in seconds, largest first.
    const UNITS: [(char, u64); 5] = [
        ('w', 604_800),
        ('d', 86_400),
        ('h', 3_600),
        ('m', 60),
        ('s', 1),
    ];

    /// The interval in seconds.
    #[must_use]
    pub const fn as_secs(self) -> u64 {
        self.seconds.get()
    }

    /// The interval.
    #[must_use]
    pub const fn duration(self) -> Duration {
        Duration::from_secs(self.seconds.get())
    }
}

impl FromStr for Every {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        const FORM: &str =
            "an interval is a whole number and one of the units s, m, h, d and w, such as `1d`";
        let mut chars = text.chars();
        let unit = chars.next_back().ok_or(FORM)?;
        let (_, length) = Self::UNITS
            .into_iter()
            .find(|(name, _)| *name == unit)
            .ok_or(FORM)?;
        let count = chars.as_str();
        if count.is_empty() || !count.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(FORM);
        }
        let count: u64 = count.parse().map_err(|_| "the interval is too long")?;
        let seconds = count
            .checked_mul(length)
            .ok_or("the interval is too long")?;
        NonZeroU64::new(seconds)
            .map(|seconds| Self { seconds })
            .ok_or("an interval of zero is no interval; give one of at least `1s`")
    }
}

/// In the largest unit that divides it: `86400` seconds is `1d`.
impl fmt::Display for Every {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let seconds = self.seconds.get();
        let (unit, length) = Self::UNITS
            .into_iter()
            .find(|(_, length)| seconds.is_multiple_of(*length))
            .unwrap_or(('s', 1));
        write!(f, "{}{unit}", seconds / length)
    }
}

/// One `[[consumer]]`: the code that depends on some of the endpoints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsumerConfig {
    /// The consumer, as `kepler-model` speaks of it. Its origin is always
    /// `declared`.
    pub consumer: Consumer,
    /// The endpoints it uses.
    pub uses: BTreeSet<Use>,
    /// Where its `repo` is.
    pub place: Place,
}

/// An endpoint of a vendor, written `mollie:GET /payments/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Use {
    /// The vendor.
    pub vendor: VendorId,
    /// The endpoint.
    pub endpoint: Endpoint,
}

impl fmt::Display for Use {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.vendor, self.endpoint)
    }
}

/// One `[[import]]`: cassettes the tests already record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// Where the cassettes are, relative to the directory `kepler.toml` is
    /// in.
    pub glob: String,
    /// The vendor each host's exchanges belong to.
    pub vendor_by_host: BTreeMap<String, VendorId>,
    /// Where its `glob` is.
    pub place: Place,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interval_is_a_count_and_a_unit() {
        for (text, seconds, shown) in [
            ("1d", 86_400, "1d"),
            ("24h", 86_400, "1d"),
            ("90m", 5_400, "90m"),
            ("2w", 1_209_600, "2w"),
            ("45s", 45, "45s"),
        ] {
            let every: Every = text.parse().unwrap();
            assert_eq!(every.as_secs(), seconds, "{text}");
            assert_eq!(every.to_string(), shown, "{text}");
        }
        for bad in [
            "",
            "d",
            "1",
            "1y",
            "-1d",
            "1.5h",
            " 1d",
            "0h",
            "99999999999999999999w",
        ] {
            assert!(bad.parse::<Every>().is_err(), "{bad:?} was accepted");
        }
    }

    #[test]
    fn a_surface_reaches_inward_only_when_it_is_internal() {
        let mut surface = SurfaceConfig {
            surface: Surface {
                id: SurfaceId::new("local").unwrap(),
                base: "http://localhost:8989/api/v3".to_owned(),
                environment: Environment::Live,
                auth: None,
            },
            internal: false,
            place: Place::new(1, 1),
            auth_place: None,
        };
        assert_eq!(surface.policy(), Policy::STANDARD);
        surface.internal = true;
        assert_eq!(surface.policy(), Policy::STANDARD.internal_allowed());
    }
}
