//! `signals/<vendor>/cursors.json`: how far each signal source of a vendor
//! has been read (SPEC 3.6, 3.8).

use std::collections::BTreeMap;

use kepler_model::SignalSource;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// The cursor of each signal source of one vendor.
///
/// What a cursor holds is the reader's own: a feed keeps the entries it
/// has seen and its validators, a registry its latest version, a page
/// region its content hash. The store keeps each as the JSON its reader
/// wrote, and hands it back as the type the reader asks for.
///
/// Written as a list of `{"cursor": …, "source": …}`, in the order of the
/// sources, since a source is an object and no key of one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cursors(BTreeMap<SignalSource, Value>);

/// One entry of the file.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    source: SignalSource,
    cursor: Value,
}

impl Cursors {
    /// The cursor of `source`, read as a `T`; nothing where the source has
    /// none yet.
    ///
    /// # Errors
    ///
    /// When the cursor held is not a `T`.
    pub fn get<T: DeserializeOwned>(
        &self,
        source: &SignalSource,
    ) -> Result<Option<T>, serde_json::Error> {
        self.0
            .get(source)
            .map(|cursor| T::deserialize(cursor))
            .transpose()
    }

    /// Sets the cursor of `source` to `cursor`.
    ///
    /// # Errors
    ///
    /// When `cursor` cannot be written as JSON.
    pub fn set<T: Serialize>(
        &mut self,
        source: SignalSource,
        cursor: &T,
    ) -> Result<(), serde_json::Error> {
        self.0.insert(source, serde_json::to_value(cursor)?);
        Ok(())
    }

    /// Forgets the cursor of `source`, which the configuration no longer
    /// names. Whether it had one.
    pub fn remove(&mut self, source: &SignalSource) -> bool {
        self.0.remove(source).is_some()
    }

    /// The sources that have a cursor, in order.
    pub fn sources(&self) -> impl Iterator<Item = &SignalSource> {
        self.0.keys()
    }

    /// Whether no source has a cursor.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Serialize for Cursors {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let entries: Vec<Entry> = self
            .0
            .iter()
            .map(|(source, cursor)| Entry {
                source: source.clone(),
                cursor: cursor.clone(),
            })
            .collect();
        entries.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Cursors {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let entries = Vec::<Entry>::deserialize(deserializer)?;
        let mut cursors = BTreeMap::new();
        for Entry { source, cursor } in entries {
            if cursors.insert(source, cursor).is_some() {
                return Err(serde::de::Error::custom(
                    "a source has two cursors; keep one",
                ));
            }
        }
        Ok(Self(cursors))
    }
}

#[cfg(test)]
mod tests {
    use kepler_model::Registry;
    use serde_json::json;

    use super::*;
    use crate::render::to_json;

    fn sdk(package: &str) -> SignalSource {
        SignalSource::Sdk {
            registry: Registry::Npm,
            package: package.to_owned(),
        }
    }

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Latest {
        version: String,
    }

    #[test]
    fn a_cursor_is_handed_back_as_the_type_it_was_set_as() {
        let mut cursors = Cursors::default();
        assert_eq!(cursors.get::<Latest>(&sdk("a")).unwrap(), None);
        let latest = Latest {
            version: "2.0.0".to_owned(),
        };
        cursors.set(sdk("a"), &latest).unwrap();
        assert_eq!(cursors.get::<Latest>(&sdk("a")).unwrap(), Some(latest));
        assert!(cursors.get::<u64>(&sdk("a")).is_err());
        assert!(cursors.remove(&sdk("a")));
        assert!(cursors.is_empty());
    }

    #[test]
    fn the_file_lists_the_sources_in_order_whatever_order_they_were_set_in() {
        let mut one = Cursors::default();
        let mut two = Cursors::default();
        for package in ["b", "a", "c"] {
            one.set(sdk(package), &json!({"seen": [package]})).unwrap();
        }
        for package in ["c", "a", "b"] {
            two.set(sdk(package), &json!({"seen": [package]})).unwrap();
        }
        let text = to_json(&one).unwrap();
        assert_eq!(text, to_json(&two).unwrap());
        let read: Cursors = serde_json::from_str(&text).unwrap();
        assert_eq!(read, one);
        let sources: Vec<&SignalSource> = read.sources().collect();
        assert_eq!(sources, [&sdk("a"), &sdk("b"), &sdk("c")]);
    }

    #[test]
    fn a_file_with_two_cursors_for_one_source_is_refused() {
        let text = r#"[
            {"source": {"kind": "status", "url": "https://status.example"}, "cursor": 1},
            {"source": {"kind": "status", "url": "https://status.example"}, "cursor": 2}
        ]"#;
        let refused = serde_json::from_str::<Cursors>(text).unwrap_err();
        assert!(refused.to_string().contains("two cursors"), "{refused}");
    }
}
