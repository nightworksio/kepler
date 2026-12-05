//! The store: the `.kepler/` directory read and written through its
//! layout.

use std::path::{Path, PathBuf};

use kepler_model::{Endpoint, Run, RunId, Shape, StatusClass, VendorId};
use lunarlight_cassette::Cassette;
use lunarlight_clock::Clock;
use lunarlight_secret::Secret;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::cursors::Cursors;
use crate::disk;
use crate::error::StoreError;
use crate::findings::Findings;
use crate::guard::Guard;
use crate::layout::{self, Month, SpecVersion, StorePath};
use crate::render;
use crate::scrubbed::Scrubbed;
use crate::templates::{self, Templates};

/// The `.kepler/` directory of SPEC 3.8.
///
/// Every write is atomic and every file deterministic: the same value is
/// written as the same bytes. Every file is looked through for the secrets
/// the store was told of with [`Store::knowing`] before it is written, and
/// refused whole where one is in it; a cassette is written only when it is
/// [`Scrubbed`]. The time is the clock's: when a run started and finished,
/// and which cassettes rotation removes.
pub struct Store<C> {
    root: PathBuf,
    clock: C,
    guard: Guard,
}

impl<C: Clock> Store<C> {
    /// The store whose root is `root`, e.g. `.kepler`, telling the time by
    /// `clock`. Nothing is read or made until it is asked for: a store that
    /// does not exist yet reads as empty.
    ///
    /// # Errors
    ///
    /// [`StoreError::Rules`] when the scrubbing rules that ship with
    /// `lunarlight-redact` cannot be built, which is a fault of that crate.
    pub fn open(root: impl Into<PathBuf>, clock: C) -> Result<Self, StoreError> {
        Ok(Self {
            root: root.into(),
            clock,
            guard: Guard::new(Vec::new())?,
        })
    }

    /// The same store, refusing to write any of `secrets` and removing them
    /// from a run's error messages: hand it every secret the run holds.
    ///
    /// # Errors
    ///
    /// [`StoreError::Rules`] when the secrets are too many to look for.
    pub fn knowing(
        self,
        secrets: impl IntoIterator<Item = Secret<String>>,
    ) -> Result<Self, StoreError> {
        Ok(Self {
            guard: Guard::new(secrets.into_iter().collect())?,
            ..self
        })
    }

    /// The store's root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    // Shapes.

    /// The shape of `endpoint` and `class` of `vendor`; nothing where none
    /// has been learned.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, or is not the shape its path names.
    pub fn shape(
        &self,
        vendor: &VendorId,
        endpoint: &Endpoint,
        class: StatusClass,
    ) -> Result<Option<Shape>, StoreError> {
        let path = layout::shape(vendor, endpoint, class)?;
        let Some(shape) = self.read_json::<Shape>(&path)? else {
            return Ok(None);
        };
        if &shape.vendor != vendor || shape.status_class != class {
            return Err(misplaced(&path, &shape));
        }
        if &shape.endpoint != endpoint {
            return Err(StoreError::Collision {
                path,
                held: shape.endpoint,
                wanted: endpoint.clone(),
            });
        }
        Ok(Some(shape))
    }

    /// Every shape of `vendor`, in the order of their paths.
    ///
    /// # Errors
    ///
    /// When a file cannot be read, or a file or directory under
    /// `shapes/<vendor>/` is not one the store writes.
    pub fn shapes(&self, vendor: &VendorId) -> Result<Vec<Shape>, StoreError> {
        let directory = layout::vendor_shapes(vendor);
        let mut shapes = Vec::new();
        for entry in self.entries(&directory)? {
            let path = directory.join(&entry.name);
            let Some(endpoint) =
                layout::endpoint_of_directory(&entry.name).filter(|_| entry.directory)
            else {
                return Err(StoreError::Invalid {
                    path,
                    why: "is not the directory of an endpoint".to_owned(),
                });
            };
            for file in self.entries(&path)? {
                let class = status_class_of(&file.name).filter(|_| !file.directory);
                let Some(class) = class else {
                    return Err(StoreError::Invalid {
                        path: path.join(&file.name),
                        why: "is not the shape of a status class, such as 2xx.json".to_owned(),
                    });
                };
                if let Some(shape) = self.shape(vendor, &endpoint, class)? {
                    shapes.push(shape);
                }
            }
        }
        Ok(shapes)
    }

    /// Writes `shape` to its file, which its vendor, endpoint and status
    /// class name.
    ///
    /// # Errors
    ///
    /// [`StoreError::Collision`] where the file holds the shape of an
    /// endpoint that differs only in case, [`StoreError::Leak`] where the
    /// shape holds a secret the store knows, and when the file cannot be
    /// written.
    pub fn write_shape(&self, shape: &Shape) -> Result<StorePath, StoreError> {
        let path = layout::shape(&shape.vendor, &shape.endpoint, shape.status_class)?;
        if let Some(held) = self.read_json::<Shape>(&path)?
            && held.endpoint != shape.endpoint
        {
            return Err(StoreError::Collision {
                path,
                held: held.endpoint,
                wanted: shape.endpoint.clone(),
            });
        }
        self.write_json(&path, shape)?;
        Ok(path)
    }

    // Cassettes.

    /// Writes what `run` recorded of `vendor` to
    /// `cassettes/<vendor>/<yyyy-mm>/<run-id>.json`, under the month the run
    /// started in.
    ///
    /// Where the file is there already and holds the same exchanges, taken
    /// at other times or answered in other times, it is kept as it is, so a
    /// recording made again shows no diff.
    ///
    /// # Errors
    ///
    /// [`StoreError::Leak`] where the cassette holds a secret the store
    /// knows, [`StoreError::Invalid`] where it or the file there is not one
    /// a reader takes, and when the file cannot be written.
    pub fn write_cassette(
        &self,
        run: &Run,
        vendor: &VendorId,
        cassette: Scrubbed,
    ) -> Result<StorePath, StoreError> {
        let path = layout::cassette(vendor, Month::of(run.started), &run.id);
        let recorded = cassette.into_cassette();
        let kept = match self.read_cassette(&path)? {
            Some(written) => recorded.over(written),
            None => recorded,
        };
        let text = kept.to_json().map_err(|error| StoreError::Invalid {
            path: path.clone(),
            why: error.to_string(),
        })?;
        // The file as a reader takes it, so a secret its text escapes is
        // looked for as well.
        let value: Value = serde_json::from_str(&text).map_err(|error| StoreError::Invalid {
            path: path.clone(),
            why: error.to_string(),
        })?;
        self.put_json(&path, &value, &text)?;
        Ok(path)
    }

    /// The cassette `run` recorded of `vendor` in `month`; nothing where
    /// there is none, or rotation removed it.
    ///
    /// It is handed back as a plain cassette: to write it again, it goes
    /// through the gate again.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, or is no cassette.
    pub fn cassette(
        &self,
        vendor: &VendorId,
        month: Month,
        run: &RunId,
    ) -> Result<Option<Cassette>, StoreError> {
        self.read_cassette(&layout::cassette(vendor, month, run))
    }

    /// The cassettes of `vendor`, as the month and the run each is filed
    /// under, oldest month first.
    ///
    /// # Errors
    ///
    /// When a directory cannot be read, or holds what the store does not
    /// write.
    pub fn cassettes(&self, vendor: &VendorId) -> Result<Vec<(Month, RunId)>, StoreError> {
        let directory = layout::vendor_cassettes(vendor);
        let mut found = Vec::new();
        for (month, path) in self.months(&directory)? {
            for file in self.entries(&path)? {
                let run = file
                    .name
                    .strip_suffix(".json")
                    .and_then(|stem| RunId::new(stem).ok())
                    .filter(|_| !file.directory);
                let Some(run) = run else {
                    return Err(StoreError::Invalid {
                        path: path.join(&file.name),
                        why: "is not the cassette of a run, such as <run-id>.json".to_owned(),
                    });
                };
                found.push((month, run));
            }
        }
        Ok(found)
    }

    /// Removes the cassettes of every vendor filed under a month older than
    /// [`Month::oldest_kept`] by the clock, and hands back the month
    /// directories it removed, in order. SPEC 3.8: keep 3 months.
    ///
    /// It removes nothing through a symbolic link: not under a root, a
    /// `cassettes`, a vendor's or a month's directory that is one, and no
    /// file that is one.
    ///
    /// # Errors
    ///
    /// [`StoreError::Link`] where a link is on the way, and when a directory
    /// cannot be read or removed, or holds what the store does not write;
    /// what was removed before stays removed.
    pub fn rotate(&self) -> Result<Vec<StorePath>, StoreError> {
        let oldest = Month::oldest_kept(self.clock.now());
        let mut removed = Vec::new();
        self.unlinked(&layout::cassettes())?;
        for vendor in self.entries(&layout::cassettes())? {
            let directory = layout::cassettes().join(&vendor.name);
            if !vendor.directory || VendorId::new(&vendor.name).is_err() {
                return Err(StoreError::Invalid {
                    path: directory,
                    why: "is not the directory of a vendor".to_owned(),
                });
            }
            for (month, path) in self.months(&directory)? {
                if month >= oldest {
                    continue;
                }
                // Every file, a temp file a crash left among them.
                let directory = self.unlinked(&path)?;
                let files = disk::every_entry(&directory).map_err(io(&path))?;
                for file in files {
                    let file = path.join(&file.name);
                    let on_disk = self.unlinked(&file)?;
                    disk::remove_file(&on_disk).map_err(io(&file))?;
                }
                disk::remove_directory(&self.unlinked(&path)?).map_err(io(&path))?;
                removed.push(path);
            }
        }
        Ok(removed)
    }

    // Specs.

    /// Writes `document`, version `version` of `vendor`'s published OpenAPI
    /// or AsyncAPI document, with its keys sorted.
    ///
    /// # Errors
    ///
    /// [`StoreError::Leak`] where it holds a secret the store knows, and
    /// when the file cannot be written.
    pub fn write_spec(
        &self,
        vendor: &VendorId,
        version: &SpecVersion,
        document: &Value,
    ) -> Result<StorePath, StoreError> {
        let path = layout::spec(vendor, version);
        self.write_json(&path, document)?;
        Ok(path)
    }

    /// Version `version` of `vendor`'s document; nothing where it is not
    /// kept.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, or is not JSON.
    pub fn spec(
        &self,
        vendor: &VendorId,
        version: &SpecVersion,
    ) -> Result<Option<Value>, StoreError> {
        self.read_json(&layout::spec(vendor, version))
    }

    /// The versions of `vendor`'s document that are kept, in the order of
    /// their names.
    ///
    /// # Errors
    ///
    /// When the directory cannot be read, or holds what the store does not
    /// write.
    pub fn spec_versions(&self, vendor: &VendorId) -> Result<Vec<SpecVersion>, StoreError> {
        let directory = layout::vendor_specs(vendor);
        let mut found = Vec::new();
        for file in self.entries(&directory)? {
            let version = file
                .name
                .strip_suffix(".json")
                .and_then(SpecVersion::new)
                .filter(|_| !file.directory);
            let Some(version) = version else {
                return Err(StoreError::Invalid {
                    path: directory.join(&file.name),
                    why: "is not a version of a document, such as <version>.json".to_owned(),
                });
            };
            found.push(version);
        }
        Ok(found)
    }

    // Cursors, templates and findings.

    /// The cursors of `vendor`'s signal sources; none where none was kept.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, or is not a list of cursors.
    pub fn cursors(&self, vendor: &VendorId) -> Result<Cursors, StoreError> {
        Ok(self
            .read_json(&layout::cursors(vendor))?
            .unwrap_or_default())
    }

    /// Writes the cursors of `vendor`'s signal sources.
    ///
    /// # Errors
    ///
    /// [`StoreError::Leak`] where a cursor holds a secret the store knows,
    /// and when the file cannot be written.
    pub fn write_cursors(
        &self,
        vendor: &VendorId,
        cursors: &Cursors,
    ) -> Result<StorePath, StoreError> {
        let path = layout::cursors(vendor);
        self.write_json(&path, cursors)?;
        Ok(path)
    }

    /// The inferred path templates; none where none was kept.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, or is not TOML of templates.
    pub fn templates(&self) -> Result<Templates, StoreError> {
        let path = layout::templates();
        let Some(text) = self.read_text(&path)? else {
            return Ok(Templates::default());
        };
        toml::from_str(&text).map_err(|error| StoreError::Invalid {
            path,
            why: error.message().to_owned(),
        })
    }

    /// Writes the inferred path templates.
    ///
    /// # Errors
    ///
    /// [`StoreError::Leak`] where a template holds a secret the store
    /// knows, and when the file cannot be written.
    pub fn write_templates(&self, templates: &Templates) -> Result<StorePath, StoreError> {
        let path = layout::templates();
        let text =
            render::toml(templates::HEADER, templates).map_err(|error| StoreError::Invalid {
                path: path.clone(),
                why: error.to_string(),
            })?;
        self.put_toml(&path, &text)?;
        Ok(path)
    }

    /// Every finding by its id; none where none was kept.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, is not findings, or files a finding
    /// under an id that is not the one its vendor and cause give.
    pub fn findings(&self) -> Result<Findings, StoreError> {
        let path = layout::findings();
        let findings: Findings = self.read_json(&path)?.unwrap_or_default();
        if let Some(id) = findings.misfiled() {
            return Err(StoreError::Invalid {
                path,
                why: format!(
                    "the finding under {id} does not have the id its vendor and cause give"
                ),
            });
        }
        Ok(findings)
    }

    /// Writes every finding by its id.
    ///
    /// # Errors
    ///
    /// [`StoreError::Leak`] where a finding holds a secret the store knows,
    /// and when the file cannot be written.
    pub fn write_findings(&self, findings: &Findings) -> Result<StorePath, StoreError> {
        let path = layout::findings();
        self.write_json(&path, findings)?;
        Ok(path)
    }

    // Runs.

    /// The record of a run that starts now, by the clock, with nothing in
    /// it yet.
    #[must_use]
    pub fn start(&self, id: RunId) -> Run {
        let now = self.clock.now();
        Run {
            id,
            started: now,
            finished: now,
            probes: Vec::new(),
            sources: Vec::new(),
            budget: std::collections::BTreeMap::new(),
            errors: Vec::new(),
        }
    }

    /// Finishes `run` now, by the clock, and writes its record to
    /// `runs/<run-id>.json`, each error message scrubbed by every rule of
    /// `lunarlight-redact` and of the secrets the store knows. Hands back
    /// the record as it was written.
    ///
    /// # Errors
    ///
    /// [`StoreError::Leak`] where the record still holds a secret the store
    /// knows, and when the file cannot be written.
    pub fn finish(&self, mut run: Run) -> Result<Run, StoreError> {
        run.finished = self.clock.now();
        for error in &mut run.errors {
            error.message = self.guard.message(&error.message);
        }
        self.write_json(&layout::run(&run.id), &run)?;
        Ok(run)
    }

    /// The record of run `id`; nothing where none was kept.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, or is not the record of that run.
    pub fn run(&self, id: &RunId) -> Result<Option<Run>, StoreError> {
        let path = layout::run(id);
        let run = self.read_json::<Run>(&path)?;
        if let Some(run) = &run
            && &run.id != id
        {
            return Err(StoreError::Invalid {
                path,
                why: format!("holds the record of run {}", run.id),
            });
        }
        Ok(run)
    }

    // The disk, through the guard.
    //
    // A file reaches the disk through `put_json` or `put_toml`, which look
    // for a known secret in what a reader of the file takes (its strings and
    // keys, where an escape may hide one from its text) and then hand it to
    // `put`, which looks in its text and writes it where no link leads.

    /// Writes `value` as JSON in the store's one form.
    fn write_json<T: Serialize + ?Sized>(
        &self,
        path: &StorePath,
        value: &T,
    ) -> Result<(), StoreError> {
        let value = serde_json::to_value(value).map_err(|error| StoreError::Invalid {
            path: path.clone(),
            why: error.to_string(),
        })?;
        self.put_json(path, &value, &render::json(&value))
    }

    /// Writes `text`, which is `value` written as JSON.
    fn put_json(&self, path: &StorePath, value: &Value, text: &str) -> Result<(), StoreError> {
        if self.guard.finds_in(value) {
            return Err(StoreError::Leak { path: path.clone() });
        }
        self.put(path, text)
    }

    /// Writes `text`, which is TOML, read back first so each of its strings
    /// and keys is looked through as a reader takes it.
    fn put_toml(&self, path: &StorePath, text: &str) -> Result<(), StoreError> {
        let invalid = |why: String| StoreError::Invalid {
            path: path.clone(),
            why,
        };
        let table: toml::Table =
            toml::from_str(text).map_err(|error| invalid(error.message().to_owned()))?;
        let value = serde_json::to_value(&table).map_err(|error| invalid(error.to_string()))?;
        if self.guard.finds_in(&value) {
            return Err(StoreError::Leak { path: path.clone() });
        }
        self.put(path, text)
    }

    /// Writes `text`, unless it holds a secret the store knows or a symbolic
    /// link is on the way. Only `put_json` and `put_toml` call it.
    fn put(&self, path: &StorePath, text: &str) -> Result<(), StoreError> {
        if self.guard.finds(text) {
            return Err(StoreError::Leak { path: path.clone() });
        }
        disk::write(&self.unlinked(path)?, text.as_bytes()).map_err(io(path))
    }

    /// Where `path` is on the disk, unless the root or a file or directory
    /// on the way to it is a symbolic link. See `disk::first_link` for the
    /// window between this look and the use.
    fn unlinked(&self, path: &StorePath) -> Result<PathBuf, StoreError> {
        match disk::first_link(&self.root, path.segments()).map_err(io(path))? {
            Some(depth) => Err(StoreError::Link {
                path: path.prefix(depth),
            }),
            None => Ok(path.under(&self.root)),
        }
    }

    fn read_text(&self, path: &StorePath) -> Result<Option<String>, StoreError> {
        disk::read(&path.under(&self.root)).map_err(io(path))
    }

    fn read_json<T: DeserializeOwned>(&self, path: &StorePath) -> Result<Option<T>, StoreError> {
        let Some(text) = self.read_text(path)? else {
            return Ok(None);
        };
        serde_json::from_str(&text)
            .map(Some)
            .map_err(|error| StoreError::Invalid {
                path: path.clone(),
                why: error.to_string(),
            })
    }

    fn read_cassette(&self, path: &StorePath) -> Result<Option<Cassette>, StoreError> {
        let Some(text) = self.read_text(path)? else {
            return Ok(None);
        };
        Cassette::from_json(&text)
            .map(Some)
            .map_err(|error| StoreError::Invalid {
                path: path.clone(),
                why: error.to_string(),
            })
    }

    fn entries(&self, directory: &StorePath) -> Result<Vec<disk::Entry>, StoreError> {
        disk::entries(&directory.under(&self.root)).map_err(io(directory))
    }

    /// The month directories under `directory`, oldest first.
    fn months(&self, directory: &StorePath) -> Result<Vec<(Month, StorePath)>, StoreError> {
        let mut months = Vec::new();
        for entry in self.entries(directory)? {
            let path = directory.join(&entry.name);
            self.unlinked(&path)?;
            let Some(month) = Month::parse(&entry.name).filter(|_| entry.directory) else {
                return Err(StoreError::Invalid {
                    path,
                    why: "is not the directory of a month, such as 2026-12".to_owned(),
                });
            };
            months.push((month, path));
        }
        Ok(months)
    }
}

/// The status class a shape's file is named for, e.g. `2xx.json`.
fn status_class_of(name: &str) -> Option<StatusClass> {
    let class = name.strip_suffix(".json")?;
    (1..=5)
        .filter_map(|first| StatusClass::of(first * 100))
        .find(|one| one.as_str() == class)
}

fn misplaced(path: &StorePath, shape: &Shape) -> StoreError {
    StoreError::Invalid {
        path: path.clone(),
        why: format!(
            "holds the {} shape of {} of {}",
            shape.status_class, shape.endpoint, shape.vendor
        ),
    }
}

fn io(path: &StorePath) -> impl FnOnce(std::io::Error) -> StoreError + '_ {
    move |source| StoreError::Io {
        path: path.clone(),
        source,
    }
}
