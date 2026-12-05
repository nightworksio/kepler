//! The names things are known by: vendors, surfaces, runs and secrets.
//!
//! Each name is checked when it is made and when it is read, so a name that
//! reaches a path in the store (`shapes/<vendor>/…`, `runs/<run-id>.json`) or
//! the input of a finding id is always one of the shapes below. The rule is
//! also published as the `pattern` of the name's schema.

use std::error::Error;
use std::fmt;

/// A text that is not a valid name of its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidName {
    pub(crate) what: &'static str,
    pub(crate) text: String,
    pub(crate) why: &'static str,
}

impl InvalidName {
    /// What kind of name was asked for, e.g. `vendor id`.
    #[must_use]
    pub fn what(&self) -> &'static str {
        self.what
    }

    /// The text that was refused.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Which rule it breaks, said as what a valid name does.
    #[must_use]
    pub fn why(&self) -> &'static str {
        self.why
    }
}

impl fmt::Display for InvalidName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not a valid {}: {}",
            self.text, self.what, self.why
        )
    }
}

impl Error for InvalidName {}

/// Declares a checked name: its type, its constructor, its text, serde in
/// both directions and its schema. Every path is written in full, so a
/// module of the crate declares one without its imports.
macro_rules! checked_name {
    (
        $(#[$meta:meta])*
        $name:ident {
            what: $what:literal,
            pattern: $pattern:literal,
            check: $check:path $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            #[doc = concat!("The rule a ", $what, " is held to, as a regular expression.")]
            pub const PATTERN: &'static str = $pattern;

            #[doc = concat!("A ", $what, ", checked.")]
            ///
            /// # Errors
            ///
            /// [`InvalidName`] when the text breaks the rule the type's
            /// documentation gives.
            pub fn new(text: impl Into<String>) -> Result<Self, $crate::name::InvalidName> {
                let text = text.into();
                match $check(&text) {
                    Ok(()) => Ok(Self(text)),
                    Err(why) => Err($crate::name::InvalidName {
                        what: $what,
                        text,
                        why,
                    }),
                }
            }

            /// The name, as it is written.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl ::std::str::FromStr for $name {
            type Err = $crate::name::InvalidName;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                Self::new(text)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl ::serde::Serialize for $name {
            fn serialize<S: ::serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.0)
            }
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D: ::serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = <String as ::serde::Deserialize>::deserialize(deserializer)?;
                Self::new(text).map_err(<D::Error as ::serde::de::Error>::custom)
            }
        }

        impl ::schemars::JsonSchema for $name {
            fn schema_name() -> ::std::borrow::Cow<'static, str> {
                ::std::borrow::Cow::Borrowed(stringify!($name))
            }

            fn json_schema(_: &mut ::schemars::SchemaGenerator) -> ::schemars::Schema {
                ::schemars::json_schema!({
                    "description": concat!("A ", $what, ": ", $pattern),
                    "type": "string",
                    "pattern": $pattern,
                })
            }
        }
    };
}

pub(crate) use checked_name;

checked_name! {
    /// A vendor's id, e.g. `mollie` or `discord`: what `[[vendor]] id`
    /// says, and a directory name in the store.
    ///
    /// One to 64 characters: lowercase ASCII letters, digits, `-` and `_`,
    /// starting with a letter or a digit. SPEC 3.3 shows ids of that kind and
    /// says no more; this is the smallest rule under which an id is always a
    /// safe path segment and never holds the `:` of `vendor:METHOD path`.
    VendorId {
        what: "vendor id",
        pattern: "^[a-z0-9][a-z0-9_-]{0,63}$",
        check: slug,
    }
}

checked_name! {
    /// A surface's id within its vendor, e.g. `sandbox`, held to the same
    /// rule as a [`VendorId`].
    SurfaceId {
        what: "surface id",
        pattern: "^[a-z0-9][a-z0-9_-]{0,63}$",
        check: slug,
    }
}

checked_name! {
    /// A run's id: the file name of `runs/<run-id>.json` and of the run's
    /// cassettes (SPEC 3.8), without the extension.
    ///
    /// One to 64 characters: ASCII letters, digits, `.`, `-` and `_`,
    /// starting with a letter or a digit. SPEC does not say how an id is
    /// made; whoever starts the run chooses it (the time it started, say),
    /// and this only keeps it a safe file name on every platform.
    RunId {
        what: "run id",
        pattern: "^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$",
        check: file_name,
    }
}

checked_name! {
    /// The name a secret is found under through `lunarlight-secret`, e.g.
    /// `MOLLIE_TEST_KEY`: an environment variable, a `<NAME>_FILE` variable,
    /// or a file in the secrets directory. Never the secret's value.
    ///
    /// One to 128 characters: ASCII letters, digits and `_`, not starting
    /// with a digit, which is a name every shell and every platform can set.
    SecretName {
        what: "secret name",
        pattern: "^[A-Za-z_][A-Za-z0-9_]{0,127}$",
        check: variable,
    }
}

/// The rule of [`VendorId`] and [`SurfaceId`].
fn slug(text: &str) -> Result<(), &'static str> {
    let mut chars = text.chars();
    match chars.next() {
        None => return Err("it is empty; give one of 1 to 64 characters"),
        Some(first) if first.is_ascii_lowercase() || first.is_ascii_digit() => {}
        Some(_) => return Err("it must start with a lowercase ASCII letter or a digit"),
    }
    if text.len() > 64 {
        return Err("it is longer than 64 characters");
    }
    if chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') {
        Ok(())
    } else {
        Err("it may hold only lowercase ASCII letters, digits, `-` and `_`")
    }
}

/// The rule of [`RunId`].
fn file_name(text: &str) -> Result<(), &'static str> {
    let mut chars = text.chars();
    match chars.next() {
        None => return Err("it is empty; give one of 1 to 64 characters"),
        Some(first) if first.is_ascii_alphanumeric() => {}
        Some(_) => return Err("it must start with an ASCII letter or a digit"),
    }
    if text.len() > 64 {
        return Err("it is longer than 64 characters");
    }
    if chars.all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_') {
        Ok(())
    } else {
        Err("it may hold only ASCII letters, digits, `.`, `-` and `_`")
    }
}

/// The rule of [`SecretName`].
fn variable(text: &str) -> Result<(), &'static str> {
    let mut chars = text.chars();
    match chars.next() {
        None => return Err("it is empty; give one of 1 to 128 characters"),
        Some(first) if first.is_ascii_alphabetic() || first == '_' => {}
        Some(_) => return Err("it must start with an ASCII letter or `_`"),
    }
    if text.len() > 128 {
        return Err("it is longer than 128 characters");
    }
    if chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        Ok(())
    } else {
        Err("it may hold only ASCII letters, digits and `_`")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vendor_id_is_a_lowercase_slug() {
        for good in [
            "mollie",
            "discord",
            "a",
            "0",
            "enable-banking",
            "x_y",
            &"a".repeat(64),
        ] {
            assert_eq!(VendorId::new(good).unwrap().as_str(), good);
        }
        for bad in [
            "",
            "Mollie",
            "-mollie",
            "_x",
            "mol lie",
            "mollie:x",
            "a/b",
            "é",
            &"a".repeat(65),
        ] {
            assert!(VendorId::new(bad).is_err(), "{bad:?} was accepted");
        }
    }

    #[test]
    fn a_refusal_names_the_text_and_the_rule() {
        let refused = VendorId::new("Mollie").unwrap_err();
        assert_eq!(
            refused.to_string(),
            "`Mollie` is not a valid vendor id: it must start with a lowercase ASCII letter or a digit"
        );
        assert_eq!(refused.what(), "vendor id");
        assert_eq!(refused.text(), "Mollie");
    }

    #[test]
    fn a_run_id_is_a_file_name() {
        for good in ["20261205T050000Z", "run-1", "a.b_c"] {
            assert!(RunId::new(good).is_ok(), "{good:?} was refused");
        }
        for bad in ["", ".hidden", "a/b", "a:b", "a b", "..", &"a".repeat(65)] {
            assert!(RunId::new(bad).is_err(), "{bad:?} was accepted");
        }
    }

    #[test]
    fn a_secret_name_is_a_variable_name() {
        for good in ["MOLLIE_TEST_KEY", "_X", "github_token2"] {
            assert!(SecretName::new(good).is_ok(), "{good:?} was refused");
        }
        for bad in ["", "1KEY", "KEY-NAME", "KEY NAME", "KEY=x"] {
            assert!(SecretName::new(bad).is_err(), "{bad:?} was accepted");
        }
    }

    #[test]
    fn a_name_is_checked_when_it_is_read() {
        let read: VendorId = serde_json::from_str("\"mollie\"").unwrap();
        assert_eq!(read.as_str(), "mollie");
        assert_eq!(serde_json::to_string(&read).unwrap(), "\"mollie\"");
        let refused = serde_json::from_str::<VendorId>("\"Mollie\"").unwrap_err();
        assert!(
            refused.to_string().contains("not a valid vendor id"),
            "{refused}"
        );
    }
}
