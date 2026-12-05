//! Drifts: differences between an observation and the baseline (SPEC 2,
//! 2.1, 3.6).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::endpoint::{Endpoint, StatusClass};
use crate::exchange::ExchangeRef;
use crate::pointer::JsonPointer;

/// What kind of difference a drift is: one per row of SPEC 2.1's table. The
/// severity each gets by default is named on it.
///
/// SPEC 2.1 has one row for "became nullable or optional"; it is two kinds
/// here, because a shape keeps absent and null apart (SPEC 3.5) and a
/// consumer may handle one and not the other.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum DriftKind {
    /// A field was removed: never seen in N consecutive observations (N
    /// configurable, 3 by default). Breaking.
    FieldRemoved,
    /// A field's type changed, number to string and object to array among
    /// them. Breaking.
    TypeChanged,
    /// A field that was never null became nullable. Breaking for consumers
    /// that read it, otherwise risky.
    BecameNullable,
    /// A field that was present in every observation became optional.
    /// Breaking for consumers that read it, otherwise risky.
    BecameOptional,
    /// A new value on a field marked enum-like. Risky: exhaustive matches
    /// break.
    NewEnumValue,
    /// The status code for the same probe changed class. Breaking.
    StatusClassChanged,
    /// The `Content-Type` changed. Breaking.
    ContentTypeChanged,
    /// A new field. Additive.
    NewField,
    /// A field's format changed (a date format, an id's length). Risky.
    FormatChanged,
    /// The rate-limit headers changed. Info.
    RateLimitHeadersChanged,
}

impl DriftKind {
    /// Every kind, in the order of SPEC 2.1's table.
    pub const ALL: [Self; 10] = [
        Self::FieldRemoved,
        Self::TypeChanged,
        Self::BecameNullable,
        Self::BecameOptional,
        Self::NewEnumValue,
        Self::StatusClassChanged,
        Self::ContentTypeChanged,
        Self::NewField,
        Self::FormatChanged,
        Self::RateLimitHeadersChanged,
    ];

    /// The kind as it is written, e.g. `type_changed`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FieldRemoved => "field_removed",
            Self::TypeChanged => "type_changed",
            Self::BecameNullable => "became_nullable",
            Self::BecameOptional => "became_optional",
            Self::NewEnumValue => "new_enum_value",
            Self::StatusClassChanged => "status_class_changed",
            Self::ContentTypeChanged => "content_type_changed",
            Self::NewField => "new_field",
            Self::FormatChanged => "format_changed",
            Self::RateLimitHeadersChanged => "rate_limit_headers_changed",
        }
    }
}

/// One difference between an observation and the baseline shape of an
/// endpoint and status class (SPEC 3.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Drift {
    /// The endpoint.
    pub endpoint: Endpoint,
    /// The status class of the baseline shape.
    pub status_class: StatusClass,
    /// What kind of difference it is.
    pub kind: DriftKind,
    /// The node of the shape's schema it is at; the root for a drift of the
    /// whole response (its status class, its `Content-Type`, its rate-limit
    /// headers).
    pub pointer: JsonPointer,
    /// What the baseline said, in a few words, e.g. `string` or `present in
    /// 20 of 20`. Never a value, except an enum-like one after `redact`.
    pub before: String,
    /// What the observation says, in the same words. Part of the finding's
    /// id (SPEC 3.7), so it is written the same way every time.
    pub after: String,
    /// The exchange it was seen in, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchange: Option<ExchangeRef>,
}
