//! `templates.toml`: the path templates inference proposed, for review
//! (SPEC 3.5).

use std::collections::{BTreeMap, BTreeSet};

use kepler_model::{PathTemplate, VendorId};
use serde::{Deserialize, Serialize};

/// What `templates.toml` starts with.
pub(crate) const HEADER: &str = "\
# Path templates Kepler inferred from traffic (SPEC 3.5), for review.
# A template in kepler.toml takes precedence over one here; move one there
# to keep it whatever inference later says. Written by Kepler: edits to
# this file are read, and its comments are not kept.

";

/// The inferred path templates of each vendor.
///
/// Written as one table per vendor with its templates under `paths`, in
/// order:
///
/// ```toml
/// [mollie]
/// paths = [
///     "/payments/{id}",
/// ]
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Templates(BTreeMap<VendorId, BTreeSet<PathTemplate>>);

/// One vendor's table.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    paths: BTreeSet<PathTemplate>,
}

impl Templates {
    /// Adds `path` to `vendor`'s templates. Whether it was new.
    pub fn insert(&mut self, vendor: VendorId, path: PathTemplate) -> bool {
        self.0.entry(vendor).or_default().insert(path)
    }

    /// Removes `path` from `vendor`'s templates. Whether it was there.
    pub fn remove(&mut self, vendor: &VendorId, path: &PathTemplate) -> bool {
        let Some(paths) = self.0.get_mut(vendor) else {
            return false;
        };
        let removed = paths.remove(path);
        if paths.is_empty() {
            self.0.remove(vendor);
        }
        removed
    }

    /// `vendor`'s templates, in order.
    pub fn of(&self, vendor: &VendorId) -> impl Iterator<Item = &PathTemplate> {
        self.0.get(vendor).into_iter().flatten()
    }

    /// The vendors with a template, in order.
    pub fn vendors(&self) -> impl Iterator<Item = &VendorId> {
        self.0.keys()
    }

    /// Whether no vendor has a template.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Serialize for Templates {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let tables: BTreeMap<&VendorId, Table> = self
            .0
            .iter()
            .filter(|(_, paths)| !paths.is_empty())
            .map(|(vendor, paths)| {
                (
                    vendor,
                    Table {
                        paths: paths.clone(),
                    },
                )
            })
            .collect();
        tables.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Templates {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let tables = BTreeMap::<VendorId, Table>::deserialize(deserializer)?;
        Ok(Self(
            tables
                .into_iter()
                .filter(|(_, table)| !table.paths.is_empty())
                .map(|(vendor, table)| (vendor, table.paths))
                .collect(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render;

    fn vendor(id: &str) -> VendorId {
        VendorId::new(id).unwrap()
    }

    fn path(text: &str) -> PathTemplate {
        PathTemplate::new(text).unwrap()
    }

    #[test]
    fn the_file_is_one_table_per_vendor_with_its_paths_in_order() {
        let mut templates = Templates::default();
        assert!(templates.insert(vendor("mollie"), path("/payments/{id}")));
        assert!(templates.insert(vendor("discord"), path("/channels/{id}/messages")));
        assert!(templates.insert(vendor("mollie"), path("/customers/{id}")));
        assert!(!templates.insert(vendor("mollie"), path("/customers/{id}")));
        let text = render::toml(HEADER, &templates).unwrap();
        assert_eq!(
            text.strip_prefix(HEADER).unwrap(),
            "[discord]\npaths = [\"/channels/{id}/messages\"]\n\n[mollie]\npaths = [\n    \"/customers/{id}\",\n    \"/payments/{id}\",\n]\n"
        );
        let read: Templates = toml::from_str(&text).unwrap();
        assert_eq!(read, templates);
        assert_eq!(render::toml(HEADER, &read).unwrap(), text);
    }

    #[test]
    fn a_vendor_without_templates_is_not_written() {
        let mut templates = Templates::default();
        templates.insert(vendor("mollie"), path("/payments"));
        assert!(templates.remove(&vendor("mollie"), &path("/payments")));
        assert!(!templates.remove(&vendor("mollie"), &path("/payments")));
        assert!(templates.is_empty());
        assert_eq!(render::toml("", &templates).unwrap(), "\n");
    }

    #[test]
    fn a_template_that_is_not_one_is_refused_when_read() {
        assert!(toml::from_str::<Templates>("[mollie]\npaths = [\"payments\"]\n").is_err());
        assert!(toml::from_str::<Templates>("[Mollie]\npaths = []\n").is_err());
        assert!(toml::from_str::<Templates>("[mollie]\npath = []\n").is_err());
    }
}
