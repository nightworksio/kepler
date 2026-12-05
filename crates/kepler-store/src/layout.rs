//! Where each file of the store is (SPEC 3.8), as a path from its root.
//!
//! ```text
//! .kepler/
//!   shapes/<vendor>/<endpoint>/<status-class>.json
//!   cassettes/<vendor>/<yyyy-mm>/<run-id>.json
//!   specs/<vendor>/<version>.json
//!   signals/<vendor>/cursors.json
//!   templates.toml
//!   findings.json
//!   runs/<run-id>.json
//! ```
//!
//! Every segment is made here from a checked value, and is safe on every
//! file system Kepler runs on: ASCII only, no `/`, `\`, control character or
//! character Windows refuses (`<>:"|?*`), not `.` or `..`, not ending in `.`
//! or a space, and at most 255 bytes. A vendor id, a run id and a status
//! class are safe as they are. An endpoint is not, since its template holds
//! `/` and may hold anything but whitespace, `?` and `#`, so it is written
//! as [`endpoint_directory`] says.

use std::fmt;
use std::path::{Path, PathBuf};

use jiff::Timestamp;
use jiff::tz::Offset;
use kepler_model::{Endpoint, Method, PathTemplate, RunId, StatusClass, VendorId};

/// The longest file name the file systems Kepler runs on take, in bytes.
pub const LONGEST_SEGMENT: usize = 255;

/// How many months of cassettes rotation keeps before the current one
/// (SPEC 3.8: keep 3 months).
pub const KEPT_MONTHS: i32 = 3;

/// A file or directory of the store, as a path from its root.
///
/// Written with `/` whatever the platform, as a finding's
/// [`ExchangeRef`](kepler_model::ExchangeRef) and a pull request name it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StorePath(Vec<String>);

impl StorePath {
    fn of<const N: usize>(segments: [&str; N]) -> Self {
        Self(segments.iter().map(|&segment| segment.to_owned()).collect())
    }

    /// The path of its first `count` segments.
    pub(crate) fn prefix(&self, count: usize) -> Self {
        Self(self.0.iter().take(count).cloned().collect())
    }

    /// The same path, one segment deeper.
    pub(crate) fn join(&self, segment: &str) -> Self {
        let mut segments = self.0.clone();
        segments.push(segment.to_owned());
        Self(segments)
    }

    /// Its segments, from the root.
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }

    /// Its last segment: the file's or the directory's own name.
    #[must_use]
    pub fn name(&self) -> &str {
        self.0.last().map_or("", String::as_str)
    }

    /// Where it is under the store's `root`.
    #[must_use]
    pub fn under(&self, root: &Path) -> PathBuf {
        let mut path = root.to_path_buf();
        path.extend(&self.0);
        path
    }
}

impl fmt::Display for StorePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("/"))
    }
}

/// `shapes/`.
#[must_use]
pub fn shapes() -> StorePath {
    StorePath::of(["shapes"])
}

/// `shapes/<vendor>/`.
#[must_use]
pub fn vendor_shapes(vendor: &VendorId) -> StorePath {
    StorePath::of(["shapes", vendor.as_str()])
}

/// `shapes/<vendor>/<endpoint>/<status-class>.json`: the shape of one
/// endpoint and status class.
///
/// # Errors
///
/// [`TooLong`] when the endpoint's directory would be longer than a file
/// system allows.
pub fn shape(
    vendor: &VendorId,
    endpoint: &Endpoint,
    class: StatusClass,
) -> Result<StorePath, TooLong> {
    let directory = endpoint_directory(endpoint)?;
    Ok(vendor_shapes(vendor)
        .join(&directory)
        .join(&format!("{class}.json")))
}

/// `cassettes/`.
#[must_use]
pub fn cassettes() -> StorePath {
    StorePath::of(["cassettes"])
}

/// `cassettes/<vendor>/`.
#[must_use]
pub fn vendor_cassettes(vendor: &VendorId) -> StorePath {
    StorePath::of(["cassettes", vendor.as_str()])
}

/// `cassettes/<vendor>/<yyyy-mm>/<run-id>.json`: what one run recorded of
/// one vendor, filed under the month the run started in.
#[must_use]
pub fn cassette(vendor: &VendorId, month: Month, run: &RunId) -> StorePath {
    vendor_cassettes(vendor)
        .join(&month.to_string())
        .join(&format!("{run}.json"))
}

/// `specs/<vendor>/`.
#[must_use]
pub fn vendor_specs(vendor: &VendorId) -> StorePath {
    StorePath::of(["specs", vendor.as_str()])
}

/// `specs/<vendor>/<version>.json`: one version of the vendor's published
/// OpenAPI or AsyncAPI document.
#[must_use]
pub fn spec(vendor: &VendorId, version: &SpecVersion) -> StorePath {
    vendor_specs(vendor).join(&format!("{version}.json"))
}

/// `signals/<vendor>/cursors.json`: how far each of the vendor's signal
/// sources has been read.
#[must_use]
pub fn cursors(vendor: &VendorId) -> StorePath {
    StorePath::of(["signals", vendor.as_str(), "cursors.json"])
}

/// `templates.toml`: the path templates inference proposed, for review.
#[must_use]
pub fn templates() -> StorePath {
    StorePath::of(["templates.toml"])
}

/// `findings.json`: every finding by its id.
#[must_use]
pub fn findings() -> StorePath {
    StorePath::of(["findings.json"])
}

/// `runs/<run-id>.json`: the record of one run.
#[must_use]
pub fn run(id: &RunId) -> StorePath {
    StorePath::of(["runs", &format!("{id}.json")])
}

/// An endpoint whose directory would be longer than [`LONGEST_SEGMENT`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TooLong {
    /// The endpoint.
    pub endpoint: Endpoint,
    /// How long its directory's name would be, in bytes.
    pub length: usize,
}

impl fmt::Display for TooLong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the directory of `{}` would be {} bytes long, and a file system takes at most {LONGEST_SEGMENT}; give the endpoint a shorter template in kepler.toml",
            self.endpoint, self.length
        )
    }
}

impl std::error::Error for TooLong {}

/// The directory name of `endpoint`: its method, a space, and its template
/// with every `/` written `+`, e.g. `GET +payments+{id}` for
/// `GET /payments/{id}`.
///
/// The template's ASCII letters and digits, `-`, `_`, `.`, `{`, `}` and `@`
/// are kept as they are, except a `.` that would end the name, which
/// Windows drops. Every other byte, `+` and `%` among them, is written as
/// `%` and two uppercase hexadecimal digits, so the name is ASCII, a
/// template's non-ASCII text cannot be renormalised by the file system, and
/// [`endpoint_of_directory`] reads every name back to the one endpoint it
/// came from.
///
/// Two templates that differ only in the case of a letter are two names,
/// which a file system that ignores case takes as one; the store refuses to
/// write the second shape over the first.
///
/// # Errors
///
/// [`TooLong`] when the name would be longer than [`LONGEST_SEGMENT`].
pub fn endpoint_directory(endpoint: &Endpoint) -> Result<String, TooLong> {
    let template = endpoint.path.as_str().as_bytes();
    let mut name = format!("{} ", endpoint.method);
    for (index, &byte) in template.iter().enumerate() {
        let last = index + 1 == template.len();
        match byte {
            b'/' => name.push('+'),
            b'.' if last => escape(&mut name, byte),
            _ if kept(byte) => name.push(char::from(byte)),
            _ => escape(&mut name, byte),
        }
    }
    if name.len() > LONGEST_SEGMENT {
        return Err(TooLong {
            endpoint: endpoint.clone(),
            length: name.len(),
        });
    }
    Ok(name)
}

/// The endpoint whose directory `name` is, or nothing where no endpoint's
/// directory has that name.
#[must_use]
pub fn endpoint_of_directory(name: &str) -> Option<Endpoint> {
    let (method, encoded) = name.split_once(' ')?;
    let method: Method = method.parse().ok()?;
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut rest = encoded.as_bytes();
    while let Some((&byte, after)) = rest.split_first() {
        rest = after;
        match byte {
            b'+' => bytes.push(b'/'),
            b'%' => {
                let (digits, after) = rest.split_at_checked(2)?;
                rest = after;
                bytes.push(hex_byte(digits)?);
            }
            _ if kept(byte) => bytes.push(byte),
            _ => return None,
        }
    }
    let path = PathTemplate::new(String::from_utf8(bytes).ok()?).ok()?;
    let endpoint = Endpoint::new(method, path);
    // Only the one spelling the encoder writes is read: `%41` for `A` is
    // another name for the same endpoint, and two names would be two
    // directories.
    (endpoint_directory(&endpoint).ok()? == name).then_some(endpoint)
}

/// Whether a byte of a template is written as it is.
const fn kept(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'{' | b'}' | b'@')
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

fn escape(name: &mut String, byte: u8) {
    name.push('%');
    for nibble in [byte >> 4, byte & 0x0f] {
        if let Some(&digit) = HEX.get(usize::from(nibble)) {
            name.push(char::from(digit));
        }
    }
}

/// Two uppercase hexadecimal digits, as [`escape`] writes them.
fn hex_byte(digits: &[u8]) -> Option<u8> {
    let value = |digit: u8| {
        HEX.iter()
            .position(|&one| one == digit)
            .and_then(|at| u8::try_from(at).ok())
    };
    match digits {
        [high, low] => Some(value(*high)? << 4 | value(*low)?),
        _ => None,
    }
}

/// Whether `segment` is safe as a file or directory name on every file
/// system Kepler runs on, as the module's documentation says.
#[must_use]
pub fn is_safe_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= LONGEST_SEGMENT
        && segment != "."
        && segment != ".."
        && !segment.ends_with(['.', ' '])
        && segment.bytes().all(|byte| {
            (0x20..0x7f).contains(&byte)
                && !matches!(
                    byte,
                    b'/' | b'\\' | b'<' | b'>' | b':' | b'"' | b'|' | b'?' | b'*'
                )
        })
}

/// A month of the calendar in UTC: what a cassette is filed under, and what
/// rotation counts in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month {
    year: i16,
    month: i8,
}

impl Month {
    /// Month `month` (1 to 12) of `year` (0 to 9999), or nothing where
    /// either is outside its range.
    #[must_use]
    pub fn new(year: i16, month: i8) -> Option<Self> {
        ((0..=9999).contains(&year) && (1..=12).contains(&month)).then_some(Self { year, month })
    }

    /// The month `at` falls in, in UTC.
    #[must_use]
    pub fn of(at: Timestamp) -> Self {
        let civil = Offset::UTC.to_datetime(at);
        Self {
            year: civil.year(),
            month: civil.month(),
        }
    }

    /// The year.
    #[must_use]
    pub const fn year(self) -> i16 {
        self.year
    }

    /// The month of the year, from 1.
    #[must_use]
    pub const fn month(self) -> i8 {
        self.month
    }

    /// The oldest month rotation keeps when it runs at `now`: the month
    /// [`KEPT_MONTHS`] before now's. Every cassette is so kept for at least
    /// three months, and none for more than four.
    #[must_use]
    pub fn oldest_kept(now: Timestamp) -> Self {
        let now = Self::of(now);
        let index = i32::from(now.year) * 12 + i32::from(now.month) - 1 - KEPT_MONTHS;
        let year = i16::try_from(index.div_euclid(12)).unwrap_or(i16::MIN);
        let month = i8::try_from(index.rem_euclid(12) + 1).unwrap_or(1);
        Self { year, month }
    }
}

impl fmt::Display for Month {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.year, self.month)
    }
}

impl Month {
    /// The month `text` names, written `yyyy-mm` as a month is written, or
    /// nothing where it is written in any other way.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (year, month) = text.split_once('-')?;
        let digits = |part: &str, count| {
            part.len() == count && part.bytes().all(|byte| byte.is_ascii_digit())
        };
        if !digits(year, 4) || !digits(month, 2) {
            return None;
        }
        Self::new(year.parse().ok()?, month.parse().ok()?)
    }
}

/// The name one version of a vendor's published document is kept under:
/// its version (`2.4.1`) or the date it was fetched (`2026-12-05`).
///
/// One to 64 characters: ASCII letters, digits, `.`, `-` and `_`, starting
/// with a letter or a digit, so it is a safe file name. SPEC 3.8 names it
/// `<version-or-date>`; which one is the signal reader's to choose.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpecVersion(String);

impl SpecVersion {
    /// A version, checked; nothing where `text` breaks the rule above.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let mut bytes = text.bytes();
        let first = bytes.next()?;
        let rest_ok = bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
        (first.is_ascii_alphanumeric() && rest_ok && text.len() <= 64)
            .then(|| Self(text.to_owned()))
    }

    /// The version, as it is written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SpecVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests;
