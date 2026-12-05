//! Endpoints: a method and a path template (SPEC 2), and the status class a
//! shape is learned per (SPEC 3.5).

use std::borrow::Cow;
use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// An HTTP method.
///
/// The methods an API is called with. `TRACE` and `CONNECT` are left out:
/// no vendor API is used through them, and a probe never sends them.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    /// `GET`.
    Get,
    /// `HEAD`.
    Head,
    /// `POST`.
    Post,
    /// `PUT`.
    Put,
    /// `PATCH`.
    Patch,
    /// `DELETE`.
    Delete,
    /// `OPTIONS`.
    Options,
}

impl Method {
    /// Every method, in the order they compare.
    pub const ALL: [Self; 7] = [
        Self::Get,
        Self::Head,
        Self::Post,
        Self::Put,
        Self::Patch,
        Self::Delete,
        Self::Options,
    ];

    /// The method as it is sent, e.g. `GET`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Options => "OPTIONS",
        }
    }

    /// Whether the method only reads: `GET`, `HEAD` and `OPTIONS`. Probes use
    /// only these unless they are marked `mutating` and aimed at a sandbox
    /// (AGENTS.md rule 2).
    #[must_use]
    pub const fn is_read_only(self) -> bool {
        matches!(self, Self::Get | Self::Head | Self::Options)
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Method {
    type Err = InvalidEndpoint;

    /// Reads a method written in capitals, as it is sent.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|method| method.as_str() == text)
            .ok_or_else(|| InvalidEndpoint {
                text: text.to_owned(),
                why: "the method is not one of GET, HEAD, POST, PUT, PATCH, DELETE and OPTIONS, written in capitals",
            })
    }
}

/// A text that is not a valid endpoint, method or path template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidEndpoint {
    text: String,
    why: &'static str,
}

impl InvalidEndpoint {
    /// The text that was refused.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Which rule it breaks.
    #[must_use]
    pub fn why(&self) -> &'static str {
        self.why
    }
}

impl fmt::Display for InvalidEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a valid endpoint: {}", self.text, self.why)
    }
}

impl Error for InvalidEndpoint {}

/// A path template, e.g. `/channels/{id}/messages`.
///
/// It starts with `/`, holds no whitespace, no query (`?`) and no fragment
/// (`#`), no backslash, no `%` and no control character, and no segment is `.` or
/// `..`: a probe joins the template to its surface's base, and a dot segment
/// would climb out of that base's path. Each parameter is written `{name}`, where the name is an ASCII
/// letter or `_` followed by ASCII letters, digits and `_`. Braces do not
/// nest and are always closed. The template is kept as written: whether two
/// templates are the same endpoint is decided by comparing the text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PathTemplate(String);

impl PathTemplate {
    /// The pattern of a template's schema. It holds the outline (a leading
    /// `/`, no whitespace, `?`, `#`, backslash, `%` or control character, and no
    /// `.` or `..` segment); the parameters are checked in code.
    pub const PATTERN: &'static str = r"^/(?:[^\s?#/\\%\x00-\x1F\x7F.][^\s?#/\\%\x00-\x1F\x7F]*|\.[^\s?#/\\%\x00-\x1F\x7F.][^\s?#/\\%\x00-\x1F\x7F]*|\.\.[^\s?#/\\%\x00-\x1F\x7F]+)?(?:/(?:[^\s?#/\\%\x00-\x1F\x7F.][^\s?#/\\%\x00-\x1F\x7F]*|\.[^\s?#/\\%\x00-\x1F\x7F.][^\s?#/\\%\x00-\x1F\x7F]*|\.\.[^\s?#/\\%\x00-\x1F\x7F]+)?)*$";

    /// A template, checked.
    ///
    /// # Errors
    ///
    /// [`InvalidEndpoint`] when the text breaks the rule above.
    pub fn new(text: impl Into<String>) -> Result<Self, InvalidEndpoint> {
        let text = text.into();
        match check_template(&text) {
            Ok(()) => Ok(Self(text)),
            Err(why) => Err(InvalidEndpoint { text, why }),
        }
    }

    /// The template, as it is written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The names of the template's parameters, in the order they appear.
    pub fn parameters(&self) -> impl Iterator<Item = &str> {
        self.0
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}').map(|(name, _)| name))
    }
}

/// The rule of [`PathTemplate`].
fn check_template(text: &str) -> Result<(), &'static str> {
    if !text.starts_with('/') {
        return Err("a path template starts with `/`");
    }
    if text.chars().any(char::is_whitespace) {
        return Err("a path template holds no whitespace");
    }
    if text.contains(['?', '#']) {
        return Err("a path template holds no query (`?`) and no fragment (`#`)");
    }
    if text.chars().any(|c| c == '\\' || c.is_control()) {
        return Err("a path template holds no backslash and no control character");
    }
    // A URL reads `%2e` as `.`, so `/%2e%2e/` climbs out of the base as
    // `/../` would. A value that needs encoding is a parameter, never part
    // of the template, so no `%` is taken at all.
    if text.contains('%') {
        return Err("a path template holds no `%`; an encoded value is a parameter");
    }
    if text
        .split('/')
        .any(|segment| segment == "." || segment == "..")
    {
        return Err("a path template holds no `.` or `..` segment");
    }
    let mut parameter: Option<String> = None;
    for c in text.chars() {
        match (&mut parameter, c) {
            (None, '{') => parameter = Some(String::new()),
            (None, '}') => return Err("a `}` closes no parameter"),
            (None, _) => {}
            (Some(_), '{') => return Err("parameters do not nest"),
            (Some(name), '}') => {
                if !is_parameter_name(name) {
                    return Err(
                        "a parameter is named by an ASCII letter or `_`, then ASCII letters, digits and `_`",
                    );
                }
                parameter = None;
            }
            (Some(name), _) => name.push(c),
        }
    }
    if parameter.is_some() {
        return Err("a parameter is not closed with `}`");
    }
    Ok(())
}

fn is_parameter_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl fmt::Display for PathTemplate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for PathTemplate {
    type Err = InvalidEndpoint;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::new(text)
    }
}

impl Serialize for PathTemplate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for PathTemplate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::new(text).map_err(D::Error::custom)
    }
}

impl JsonSchema for PathTemplate {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("PathTemplate")
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A path template, e.g. `/channels/{id}/messages`.",
            "type": "string",
            "pattern": Self::PATTERN,
        })
    }
}

/// An endpoint: a method and a path template, written as one text
/// `GET /channels/{id}/messages`, as SPEC 2 writes it and as a store path
/// names it (`shapes/<vendor>/<METHOD> <template>/…`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Endpoint {
    /// The method.
    pub method: Method,
    /// The path template.
    pub path: PathTemplate,
}

impl Endpoint {
    /// The pattern of an endpoint's schema.
    pub const PATTERN: &'static str = r"^(GET|HEAD|POST|PUT|PATCH|DELETE|OPTIONS) /(?:[^\s?#/\\%\x00-\x1F\x7F.][^\s?#/\\%\x00-\x1F\x7F]*|\.[^\s?#/\\%\x00-\x1F\x7F.][^\s?#/\\%\x00-\x1F\x7F]*|\.\.[^\s?#/\\%\x00-\x1F\x7F]+)?(?:/(?:[^\s?#/\\%\x00-\x1F\x7F.][^\s?#/\\%\x00-\x1F\x7F]*|\.[^\s?#/\\%\x00-\x1F\x7F.][^\s?#/\\%\x00-\x1F\x7F]*|\.\.[^\s?#/\\%\x00-\x1F\x7F]+)?)*$";

    /// An endpoint of `method` at `path`.
    #[must_use]
    pub const fn new(method: Method, path: PathTemplate) -> Self {
        Self { method, path }
    }
}

impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.method, self.path)
    }
}

impl FromStr for Endpoint {
    type Err = InvalidEndpoint;

    /// Reads `METHOD /template`, with one space between the two.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let Some((method, path)) = text.split_once(' ') else {
            return Err(InvalidEndpoint {
                text: text.to_owned(),
                why: "an endpoint is a method, one space and a path template, e.g. `GET /payments/{id}`",
            });
        };
        let method = method
            .parse()
            .map_err(|refused: InvalidEndpoint| InvalidEndpoint {
                text: text.to_owned(),
                why: refused.why,
            })?;
        let path = PathTemplate::new(path).map_err(|refused| InvalidEndpoint {
            text: text.to_owned(),
            why: refused.why,
        })?;
        Ok(Self { method, path })
    }
}

impl Serialize for Endpoint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Endpoint {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(D::Error::custom)
    }
}

impl JsonSchema for Endpoint {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Endpoint")
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "An endpoint: a method, one space and a path template, e.g. `GET /payments/{id}`.",
            "type": "string",
            "pattern": Self::PATTERN,
        })
    }
}

/// The class of an HTTP status: a shape is learned per endpoint and status
/// class (SPEC 3.5), and a change of class is a drift (SPEC 2.1).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum StatusClass {
    /// `1xx`.
    #[serde(rename = "1xx")]
    Informational,
    /// `2xx`.
    #[serde(rename = "2xx")]
    Success,
    /// `3xx`.
    #[serde(rename = "3xx")]
    Redirection,
    /// `4xx`.
    #[serde(rename = "4xx")]
    ClientError,
    /// `5xx`.
    #[serde(rename = "5xx")]
    ServerError,
}

impl StatusClass {
    /// The class of `status`, or `None` when it is outside 100 to 599.
    #[must_use]
    pub const fn of(status: u16) -> Option<Self> {
        match status {
            100..=199 => Some(Self::Informational),
            200..=299 => Some(Self::Success),
            300..=399 => Some(Self::Redirection),
            400..=499 => Some(Self::ClientError),
            500..=599 => Some(Self::ServerError),
            _ => None,
        }
    }

    /// The class as it is written, e.g. `2xx`: the file name of a shape.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Informational => "1xx",
            Self::Success => "2xx",
            Self::Redirection => "3xx",
            Self::ClientError => "4xx",
            Self::ServerError => "5xx",
        }
    }
}

impl fmt::Display for StatusClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_endpoint_is_read_and_written_as_one_text() {
        let endpoint: Endpoint = "GET /channels/{id}/messages".parse().unwrap();
        assert_eq!(endpoint.method, Method::Get);
        assert_eq!(endpoint.path.as_str(), "/channels/{id}/messages");
        assert_eq!(endpoint.to_string(), "GET /channels/{id}/messages");
        let json = serde_json::to_string(&endpoint).unwrap();
        assert_eq!(json, "\"GET /channels/{id}/messages\"");
        assert_eq!(serde_json::from_str::<Endpoint>(&json).unwrap(), endpoint);
    }

    #[test]
    fn a_template_names_its_parameters() {
        let path = PathTemplate::new("/guilds/{guild_id}/members/{user_id}").unwrap();
        assert_eq!(
            path.parameters().collect::<Vec<_>>(),
            ["guild_id", "user_id"]
        );
        assert_eq!(PathTemplate::new("/").unwrap().parameters().count(), 0);
    }

    #[test]
    fn a_malformed_endpoint_is_refused_with_its_reason() {
        for (bad, why) in [
            ("GET", "an endpoint is a method"),
            ("get /x", "the method is not one of"),
            ("TRACE /x", "the method is not one of"),
            ("GET x", "starts with `/`"),
            ("GET /x y", "no whitespace"),
            ("GET  /x", "starts with `/`"),
            ("GET /x?y=1", "no query"),
            ("GET /x#y", "no query"),
            ("GET /a/../b", "no `.` or `..` segment"),
            ("GET /..", "no `.` or `..` segment"),
            ("GET /./a", "no `.` or `..` segment"),
            ("GET /a/.", "no `.` or `..` segment"),
            ("GET /a\\b", "no backslash"),
            ("GET /a\u{0}b", "no backslash and no control"),
            ("GET /a\u{7f}", "no backslash and no control"),
            ("GET /a/%2e%2e/b", "no `%`"),
            ("GET /a/%2E%2e", "no `%`"),
            ("GET /a/.%2e", "no `%`"),
            ("GET /100%", "no `%`"),
            ("GET /{id", "not closed"),
            ("GET /id}", "closes no parameter"),
            ("GET /{a{b}}", "do not nest"),
            ("GET /{}", "a parameter is named"),
            ("GET /{1d}", "a parameter is named"),
        ] {
            let refused = bad.parse::<Endpoint>().unwrap_err();
            assert!(refused.why().contains(why), "{bad:?}: {refused}");
            assert_eq!(refused.text(), bad);
        }
    }

    #[test]
    fn the_template_pattern_agrees_with_the_check() {
        let pattern = regex::Regex::new(PathTemplate::PATTERN).unwrap();
        for text in [
            "/",
            "/a",
            "/a/",
            "//a",
            "/.well-known/openid",
            "/a/...b",
            "/a/..b/c.",
            "/v1/{name}:cancel",
            "/channels/{id}/messages",
            "/a/../b",
            "/..",
            "/.",
            "/./a",
            "/a/.",
            "/a/..",
            "/a\\b",
            "/a\u{0}b",
            "/a\u{1f}",
            "/a\u{7f}",
            "/a b",
            "/a?b",
            "/a#b",
            "/a/%2e%2e/b",
            "/a/.%2E",
            "/100%",
            "a",
        ] {
            assert_eq!(
                pattern.is_match(text),
                check_template(text).is_ok(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn the_endpoint_pattern_is_the_method_and_the_template_pattern() {
        let template = PathTemplate::PATTERN.trim_start_matches('^');
        assert_eq!(
            Endpoint::PATTERN,
            format!("^(GET|HEAD|POST|PUT|PATCH|DELETE|OPTIONS) {template}")
        );
    }

    #[test]
    fn a_status_has_a_class() {
        assert_eq!(StatusClass::of(204), Some(StatusClass::Success));
        assert_eq!(StatusClass::of(429), Some(StatusClass::ClientError));
        assert_eq!(StatusClass::of(99), None);
        assert_eq!(StatusClass::of(600), None);
        assert_eq!(
            serde_json::to_string(&StatusClass::ServerError).unwrap(),
            "\"5xx\""
        );
    }

    #[test]
    fn only_get_head_and_options_are_read_only() {
        let read_only: Vec<Method> = Method::ALL
            .into_iter()
            .filter(|method| method.is_read_only())
            .collect();
        assert_eq!(read_only, [Method::Get, Method::Head, Method::Options]);
        for method in Method::ALL {
            assert_eq!(
                serde_json::to_string(&method).unwrap(),
                format!("\"{}\"", method.as_str())
            );
        }
    }
}
