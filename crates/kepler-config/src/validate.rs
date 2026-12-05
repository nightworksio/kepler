//! From the text of `kepler.toml` to a [`Config`], or to every error in it.
//!
//! Reading goes in three steps, and stops after the first that fails: the
//! TOML syntax, then the keys and their types (`deny_unknown_fields`), then
//! the rules of each value and between values. The first two stop at their
//! first error, as a parser does; the third collects every error, so a file
//! is put right in one pass.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use kepler_model::{
    Auth, Consumer, Endpoint, Environment, InvalidName, Method, Origin, PathTemplate, Registry,
    SecretName, SignalSource, Surface, SurfaceId, VendorId, WatchedEndpoint,
};
use lunarlight_problem::{Code, Problem};
use toml::Spanned;

use crate::codes;
use crate::config::{
    Config, ConsumerConfig, Every, Import, Probe, Schedule, Settings, SurfaceConfig, Use,
    VendorConfig,
};
use crate::place::{ConfigError, Invalid, Lines, Place};
use crate::raw;

/// What every error of a file means: nothing runs on it.
const RUNS_NOTHING: &str = "Kepler runs nothing until kepler.toml is valid.";

/// Reads `text`, the contents of the file named `file`, as `kepler.toml`.
///
/// `file` is what every error's location names, written as a path from the
/// root of the repository (`kepler.toml`, `watch/kepler.toml`), never an
/// absolute one. Nothing is read from disk: the caller hands the text in.
///
/// # Errors
///
/// [`Invalid`], with every error in the file, each with its code, its line
/// and column, and what to do about it.
pub fn parse(file: &str, text: &str) -> Result<Config, Invalid> {
    let mut check = Check {
        file,
        lines: Lines::of(text),
        errors: Vec::new(),
    };
    let config = check.file(text);
    match Invalid::of(check.errors) {
        Some(invalid) => Err(invalid),
        // Every `None` on the way records an error, so this is not taken.
        // Said as an error all the same, rather than a panic.
        None => config.ok_or_else(|| {
            Invalid::one(ConfigError::new(
                Problem::new(
                    codes::SHAPE,
                    "kepler.toml could not be read, for a reason Kepler did not name.",
                    RUNS_NOTHING,
                    "Report this as a bug in Kepler, with the file.",
                ),
                file,
                Place::new(1, 1),
            ))
        }),
    }
}

/// The checks of one file, and the errors they found.
struct Check<'a> {
    file: &'a str,
    lines: Lines<'a>,
    errors: Vec<ConfigError>,
}

/// What a vendor's checks need to know of what it declares.
#[derive(Default)]
struct Declared {
    /// The surfaces whose ids are valid, by id.
    surfaces: BTreeMap<SurfaceId, Environment>,
    /// The ids of every surface, as written, valid or not.
    surface_texts: BTreeSet<String>,
    /// The endpoints that are valid.
    endpoints: BTreeSet<Endpoint>,
    /// Whether an endpoint was declared that is not valid, so a probe of an
    /// undeclared one may name that one.
    endpoints_refused: bool,
}

impl Check<'_> {
    fn refuse(
        &mut self,
        span: &Range<usize>,
        code: Code,
        what: impl Into<String>,
        todo: impl Into<String>,
    ) {
        self.refuse_meaning(span, code, what, RUNS_NOTHING, todo);
    }

    fn refuse_meaning(
        &mut self,
        span: &Range<usize>,
        code: Code,
        what: impl Into<String>,
        means: impl Into<String>,
        todo: impl Into<String>,
    ) {
        let problem = Problem::new(code, what, means, todo);
        let place = self.lines.start(span);
        self.errors
            .push(ConfigError::new(problem, self.file, place));
    }

    fn place(&self, span: &Range<usize>) -> Place {
        self.lines.start(span)
    }

    fn file(&mut self, text: &str) -> Option<Config> {
        if let Err(error) = toml::from_str::<serde::de::IgnoredAny>(text) {
            let span = error.span().unwrap_or(0..0);
            self.refuse(
                &span,
                codes::SYNTAX,
                format!(
                    "kepler.toml is not TOML here: {}",
                    sentence(error.message())
                ),
                "Correct the syntax at this place; nothing else in the file was read.",
            );
            return None;
        }
        let file = match toml::from_str::<raw::File>(text) {
            Ok(file) => file,
            Err(error) => {
                let span = error.span().unwrap_or(0..0);
                let message = error.message();
                self.refuse(&span, codes::SHAPE, sentence(message), shape_todo(message));
                return None;
            }
        };
        let settings = file
            .kepler
            .map_or_else(|| Some(Settings::default()), |raw| self.settings(raw));
        let mut vendors = Vec::new();
        let mut vendor_texts = BTreeSet::new();
        let mut vendor_ids = BTreeSet::new();
        for raw in file.vendor {
            if !vendor_texts.insert(raw.id.get_ref().clone()) {
                let id = raw.id.get_ref();
                self.refuse(
                    &raw.id.span(),
                    codes::DUPLICATE,
                    format!("The vendor `{id}` is declared twice."),
                    format!("Merge the two `[[vendor]]` tables with id `{id}` into one."),
                );
            }
            if let Some(vendor) = self.vendor(raw) {
                vendor_ids.insert(vendor.id.clone());
                vendors.push(vendor);
            }
        }
        let known = Known {
            ids: &vendor_ids,
            texts: &vendor_texts,
        };
        let consumers = self.consumers(file.consumer, &known);
        let imports = self.imports(file.import, &known);
        Some(Config {
            file: self.file.to_owned(),
            settings: settings?,
            vendors,
            consumers: consumers?,
            imports: imports?,
        })
    }

    fn settings(&mut self, raw: raw::Settings) -> Option<Settings> {
        let mut settings = Settings::default();
        let mut valid = true;
        if let Some(store) = raw.store {
            let text = store.get_ref();
            if text.trim().is_empty() || is_absolute(text) {
                valid = false;
                self.refuse(
                    &store.span(),
                    codes::VALUE,
                    format!("The store `{text}` is not a relative path."),
                    "Name the store's directory relative to kepler.toml, such as `.kepler`.",
                );
            } else {
                settings.store.clone_from(text);
            }
        }
        if let Some(schedule) = raw.schedule {
            match schedule.get_ref().parse::<Schedule>() {
                Ok(parsed) => settings.schedule = parsed,
                Err(why) => {
                    valid = false;
                    self.refuse(
                        &schedule.span(),
                        codes::VALUE,
                        format!("The schedule `{}` is not a cron expression: {why}.", schedule.get_ref()),
                        "Write five fields, minute, hour, day of the month, month and day of the week, such as `0 5 * * *` for 05:00 UTC daily.",
                    );
                }
            }
        }
        valid.then_some(settings)
    }

    fn vendor(&mut self, raw: raw::Vendor) -> Option<VendorConfig> {
        let id = self.name(&raw.id, VendorId::new, VENDOR_ID_RULE);
        let docs = match &raw.docs {
            Some(docs) => self
                .url(docs, "The docs URL", Url::Page)
                .map(|()| Some(docs.get_ref().clone())),
            None => Some(None),
        };
        let place = self.place(&raw.id.span());
        let vendor = raw.id.get_ref().clone();
        let mut declared = Declared::default();
        let surfaces = self.surfaces(&raw.surface, &vendor, &mut declared);
        let endpoints = self.endpoints(&raw.endpoint, &vendor, &mut declared);
        let signals = self.signals(&raw.signal, &vendor);
        let probes = self.probes(raw.probe, &vendor, &declared);
        Some(VendorConfig {
            id: id?,
            docs: docs?,
            surfaces: surfaces?,
            endpoints: endpoints?,
            probes: probes?,
            signals: signals?,
            place,
        })
    }

    fn surfaces(
        &mut self,
        raws: &[raw::Surface],
        vendor: &str,
        declared: &mut Declared,
    ) -> Option<Vec<SurfaceConfig>> {
        let mut surfaces = Gathered::default();
        for raw in raws {
            let text = raw.id.get_ref();
            if !declared.surface_texts.insert(text.clone()) {
                self.refuse(
                    &raw.id.span(),
                    codes::DUPLICATE,
                    format!("The vendor `{vendor}` declares the surface `{text}` twice."),
                    "Remove one of the two, or give it another id.",
                );
            }
            let surface = self.surface(raw);
            if let Some(surface) = &surface {
                declared
                    .surfaces
                    .insert(surface.surface.id.clone(), surface.surface.environment);
            }
            surfaces.add(surface);
        }
        surfaces.done()
    }

    fn endpoints(
        &mut self,
        raws: &[raw::Endpoint],
        vendor: &str,
        declared: &mut Declared,
    ) -> Option<Vec<WatchedEndpoint>> {
        let mut endpoints = Gathered::default();
        for raw in raws {
            let endpoint = self.endpoint(raw);
            if let Some(endpoint) = &endpoint
                && !declared.endpoints.insert(endpoint.endpoint())
            {
                self.refuse(
                    &raw.path.span(),
                    codes::DUPLICATE,
                    format!(
                        "The vendor `{vendor}` declares the endpoint `{}` twice.",
                        endpoint.endpoint()
                    ),
                    "Remove one of the two, and merge their `enum_like` lists.",
                );
            }
            declared.endpoints_refused |= endpoint.is_none();
            endpoints.add(endpoint);
        }
        endpoints.done()
    }

    fn signals(&mut self, raws: &[raw::Signal], vendor: &str) -> Option<Vec<SignalSource>> {
        let mut signals = Gathered::default();
        let mut seen = BTreeSet::new();
        for raw in raws {
            let signal = self.signal(raw);
            if let Some(signal) = &signal
                && !seen.insert(signal.clone())
            {
                self.refuse(
                    &raw.kind.span(),
                    codes::DUPLICATE,
                    format!("The vendor `{vendor}` declares the same signal source twice."),
                    "Remove one of the two.",
                );
            }
            signals.add(signal);
        }
        signals.done()
    }

    fn probes(
        &mut self,
        raws: Vec<raw::Probe>,
        vendor: &str,
        declared: &Declared,
    ) -> Option<Vec<Probe>> {
        let mut probes = Gathered::default();
        let mut seen = BTreeSet::new();
        for raw in raws {
            let span = raw.endpoint.span();
            let probe = self.probe(raw, vendor, declared);
            if let Some(probe) = &probe {
                let key = (
                    probe.surface.clone(),
                    probe.endpoint.clone(),
                    probe.params.clone(),
                    probe.query.clone(),
                );
                if !seen.insert(key) {
                    self.refuse(
                        &span,
                        codes::DUPLICATE,
                        format!(
                            "The vendor `{vendor}` probes `{}` on `{}` twice, with the same params and query.",
                            probe.endpoint, probe.surface
                        ),
                        "Remove one of the two, or change what it asks.",
                    );
                }
            }
            probes.add(probe);
        }
        probes.done()
    }

    fn surface(&mut self, raw: &raw::Surface) -> Option<SurfaceConfig> {
        let id = self.name(&raw.id, SurfaceId::new, SURFACE_ID_RULE);
        let base = self
            .url(
                &raw.base,
                "The base",
                Url::Base {
                    internal: raw.internal,
                },
            )
            .map(|()| raw.base.get_ref().clone());
        let environment = match raw.environment.get_ref().as_str() {
            "live" => Some(Environment::Live),
            "sandbox" => Some(Environment::Sandbox),
            other => {
                self.refuse(
                    &raw.environment.span(),
                    codes::VALUE,
                    format!("The environment `{other}` is neither `live` nor `sandbox`."),
                    "Write `live` for the vendor's production API, or `sandbox` for its test environment.",
                );
                None
            }
        };
        let (auth, auth_place) = match &raw.auth {
            Some(auth) => {
                let place = self.place(&auth.secret.span());
                (self.auth(auth).map(Some), Some(place))
            }
            None => (Some(None), None),
        };
        Some(SurfaceConfig {
            surface: Surface {
                id: id?,
                base: base?,
                environment: environment?,
                auth: auth?,
            },
            internal: raw.internal,
            place: self.place(&raw.id.span()),
            auth_place,
        })
    }

    fn auth(&mut self, raw: &raw::Auth) -> Option<Auth> {
        let secret = self.name(&raw.secret, SecretName::new, SECRET_NAME_RULE);
        let scheme = raw.scheme.get_ref().as_str();
        match (scheme, &raw.header) {
            ("bearer" | "basic", Some(header)) => {
                self.refuse(
                    &header.span(),
                    codes::SHAPE,
                    format!("The auth scheme `{scheme}` takes no `header`."),
                    "Take `header` out, or use `scheme = \"header\"` to send the secret in a header of your choosing.",
                );
                None
            }
            ("bearer", None) => Some(Auth::Bearer { secret: secret? }),
            ("basic", None) => Some(Auth::Basic { secret: secret? }),
            ("header", None) => {
                self.refuse(
                    &raw.scheme.span(),
                    codes::SHAPE,
                    "The auth scheme `header` names no header.",
                    "Add the header the secret is sent in, such as `header = \"X-Api-Key\"`.",
                );
                None
            }
            ("header", Some(header)) => {
                let name = header.get_ref();
                let valid = !name.is_empty() && name.bytes().all(is_token_byte);
                if !valid {
                    self.refuse(
                        &header.span(),
                        codes::NAME,
                        format!("`{name}` is not a header name."),
                        "Name the header as HTTP writes one: letters, digits and `-`, such as `X-Api-Key`.",
                    );
                }
                Some(Auth::Header {
                    header: valid.then(|| name.clone())?,
                    secret: secret?,
                })
            }
            (other, _) => {
                self.refuse(
                    &raw.scheme.span(),
                    codes::VALUE,
                    format!("The auth scheme `{other}` is not one Kepler knows."),
                    "Write `bearer`, `basic` (the secret is the `user:password` pair) or `header` (with `header = \"…\"`).",
                );
                None
            }
        }
    }

    fn endpoint(&mut self, raw: &raw::Endpoint) -> Option<WatchedEndpoint> {
        let method = match raw.method.get_ref().parse::<Method>() {
            Ok(method) => Some(method),
            Err(refused) => {
                self.refuse(
                    &raw.method.span(),
                    codes::ENDPOINT,
                    format!("`{}` is not a method: {}.", refused.text(), refused.why()),
                    "Write the method in capitals: GET, HEAD, POST, PUT, PATCH, DELETE or OPTIONS.",
                );
                None
            }
        };
        let path = match PathTemplate::new(raw.path.get_ref().clone()) {
            Ok(path) => Some(path),
            Err(refused) => {
                self.refuse(
                    &raw.path.span(),
                    codes::ENDPOINT,
                    format!("`{}` is not a path template: {}.", refused.text(), refused.why()),
                    "Write the path from `/`, with each parameter in braces, such as `/payments/{id}`.",
                );
                None
            }
        };
        let mut enum_like = BTreeSet::new();
        let mut valid = true;
        for field in &raw.enum_like {
            let name = field.get_ref();
            if name.is_empty() || name.chars().any(char::is_whitespace) {
                valid = false;
                self.refuse(
                    &field.span(),
                    codes::NAME,
                    format!("`{name}` is not a field name."),
                    "Name the field as the response writes it, such as `status`.",
                );
            } else if !enum_like.insert(name.clone()) {
                self.refuse(
                    &field.span(),
                    codes::DUPLICATE,
                    format!("The field `{name}` is listed twice in `enum_like`."),
                    "Remove one of the two.",
                );
            }
        }
        Some(WatchedEndpoint {
            method: method?,
            path: path?,
            enum_like: valid.then_some(enum_like)?,
        })
    }

    fn signal(&mut self, raw: &raw::Signal) -> Option<SignalSource> {
        let kind = raw.kind.get_ref().as_str();
        let kind_span = raw.kind.span();
        let fields: [(&str, Option<&Spanned<String>>); 4] = [
            ("url", raw.url.as_ref()),
            ("select", raw.select.as_ref()),
            ("registry", raw.registry.as_ref()),
            ("package", raw.package.as_ref()),
        ];
        let takes: &[&str] = match kind {
            "spec" | "status" => &["url"],
            "changelog" => &["url", "select"],
            "sdk" => &["registry", "package"],
            other => {
                self.refuse(
                    &kind_span,
                    codes::VALUE,
                    format!("The signal kind `{other}` is not one Kepler knows."),
                    "Write `changelog`, `sdk`, `status` or `spec`.",
                );
                return None;
            }
        };
        let mut valid = true;
        for (name, value) in fields {
            if let Some(value) = value.filter(|_| !takes.contains(&name)) {
                valid = false;
                self.refuse(
                    &value.span(),
                    codes::SHAPE,
                    format!("A `{kind}` signal takes no `{name}`."),
                    format!(
                        "Take `{name}` out; a `{kind}` signal takes {}.",
                        listed(takes)
                    ),
                );
            }
        }
        let required: &[&str] = if kind == "changelog" { &["url"] } else { takes };
        for name in required {
            let given = fields
                .iter()
                .any(|(field, value)| field == name && value.is_some());
            if !given {
                valid = false;
                self.refuse(
                    &kind_span,
                    codes::SHAPE,
                    format!("The `{kind}` signal has no `{name}`."),
                    format!("Add `{name}`; a `{kind}` signal takes {}.", listed(takes)),
                );
            }
        }
        if !valid {
            return None;
        }
        let url = raw.url.as_ref().map(|url| {
            self.url(url, "The signal's URL", Url::Page)
                .map(|()| url.get_ref().clone())
        });
        match kind {
            "spec" => Some(SignalSource::Spec {
                url: url.flatten()?,
            }),
            "status" => Some(SignalSource::Status {
                url: url.flatten()?,
            }),
            "changelog" => {
                let select = match &raw.select {
                    Some(select) if select.get_ref().trim().is_empty() => {
                        self.refuse(
                            &select.span(),
                            codes::VALUE,
                            "The `select` of the changelog is empty.",
                            "Give the CSS selector of the watched region, such as `main article`, or take `select` out to read a feed.",
                        );
                        None
                    }
                    Some(select) => Some(Some(select.get_ref().clone())),
                    None => Some(None),
                };
                Some(SignalSource::Changelog {
                    url: url.flatten()?,
                    select: select?,
                })
            }
            _ => self.sdk(raw.registry.as_ref()?, raw.package.as_ref()?),
        }
    }

    fn sdk(
        &mut self,
        registry: &Spanned<String>,
        package: &Spanned<String>,
    ) -> Option<SignalSource> {
        let parsed = match registry.get_ref().as_str() {
            "npm" => Some(Registry::Npm),
            "crates-io" => Some(Registry::CratesIo),
            "packagist" => Some(Registry::Packagist),
            "pypi" => Some(Registry::Pypi),
            "github" => Some(Registry::Github),
            other => {
                self.refuse(
                    &registry.span(),
                    codes::VALUE,
                    format!("The registry `{other}` is not one Kepler reads."),
                    "Write `npm`, `crates-io`, `packagist`, `pypi` or `github`.",
                );
                None
            }
        };
        let name = package.get_ref();
        let valid = if parsed == Some(Registry::Github) {
            is_repository(name)
        } else {
            !name.is_empty() && !name.chars().any(char::is_whitespace)
        };
        if !valid {
            self.refuse(
                &package.span(),
                codes::NAME,
                format!("`{name}` is not a package name."),
                if parsed == Some(Registry::Github) {
                    "Name the repository whose releases are read as `owner/name`."
                } else {
                    "Name the package as its registry does, such as `mollie/mollie-api-php`."
                },
            );
        }
        Some(SignalSource::Sdk {
            registry: parsed?,
            package: valid.then(|| name.clone())?,
        })
    }

    fn probe(&mut self, raw: raw::Probe, vendor: &str, declared: &Declared) -> Option<Probe> {
        let surface_text = raw.surface.get_ref();
        let surface = match SurfaceId::new(surface_text.clone()) {
            Ok(id) if declared.surfaces.contains_key(&id) => Some(id),
            // Declared, but refused where it is declared: said there.
            _ if declared.surface_texts.contains(surface_text) => None,
            _ => {
                let known: Vec<&str> = declared.surface_texts.iter().map(String::as_str).collect();
                self.refuse(
                    &raw.surface.span(),
                    codes::UNKNOWN,
                    format!(
                        "The probe is aimed at `{surface_text}`, which is no surface of `{vendor}`."
                    ),
                    if known.is_empty() {
                        format!("Declare the surface as a `[[vendor.surface]]` of `{vendor}`.")
                    } else {
                        format!("Aim it at {}, or declare `{surface_text}`.", listed(&known))
                    },
                );
                None
            }
        };
        let endpoint = match raw.endpoint.get_ref().parse::<Endpoint>() {
            Ok(endpoint) if declared.endpoints.contains(&endpoint) => Some(endpoint),
            Ok(_) if declared.endpoints_refused => None,
            Ok(endpoint) => {
                self.refuse(
                    &raw.endpoint.span(),
                    codes::UNKNOWN,
                    format!("The probe asks `{endpoint}`, which `{vendor}` does not declare."),
                    format!(
                        "Declare it as a `[[vendor.endpoint]]` with method = \"{}\" and path = \"{}\", or probe one that is declared.",
                        endpoint.method, endpoint.path
                    ),
                );
                None
            }
            Err(refused) => {
                self.refuse(
                    &raw.endpoint.span(),
                    codes::ENDPOINT,
                    format!("`{}` is not an endpoint: {}.", refused.text(), refused.why()),
                    "Write a method in capitals, one space and a path template, such as `GET /payments/{id}`.",
                );
                None
            }
        };
        let params = raw
            .params
            .as_ref()
            .map(|params| params.get_ref().clone())
            .unwrap_or_default();
        let params_valid = endpoint
            .as_ref()
            .is_none_or(|endpoint| self.params(&raw, endpoint, &params));
        let every = match &raw.every {
            Some(every) => match every.get_ref().parse::<Every>() {
                Ok(parsed) => Some(Some(parsed)),
                Err(why) => {
                    self.refuse(
                        &every.span(),
                        codes::VALUE,
                        format!("`{}` is not an interval: {why}.", every.get_ref()),
                        "Write a whole number and a unit, such as `30m`, `6h` or `1d`.",
                    );
                    None
                }
            },
            None => Some(None),
        };
        let mutating = raw
            .mutating
            .as_ref()
            .is_some_and(|mutating| *mutating.get_ref());
        let writes = self.writes(&raw, vendor, surface.as_ref(), endpoint.as_ref(), declared);
        Some(Probe {
            surface: surface?,
            endpoint: endpoint?,
            params: params_valid.then_some(params)?,
            query: raw.query,
            every: every?,
            mutating: (!writes).then_some(mutating)?,
            place: self.place(&raw.endpoint.span()),
        })
    }

    /// Whether `params` gives a value to each parameter of the endpoint's
    /// template and to no other.
    fn params(
        &mut self,
        raw: &raw::Probe,
        endpoint: &Endpoint,
        params: &BTreeMap<String, String>,
    ) -> bool {
        let wanted: BTreeSet<&str> = endpoint.path.parameters().collect();
        let mut valid = true;
        let missing: Vec<&str> = wanted
            .iter()
            .copied()
            .filter(|name| !params.contains_key(*name))
            .collect();
        if !missing.is_empty() {
            valid = false;
            let pairs: Vec<String> = missing
                .iter()
                .map(|name| format!("{name} = \"…\""))
                .collect();
            self.refuse(
                &raw.endpoint.span(),
                codes::ENDPOINT,
                format!(
                    "The probe of `{endpoint}` gives no value for {}.",
                    listed(&missing)
                ),
                format!(
                    "Add `params = {{ {} }}` with the value each is sent with.",
                    pairs.join(", ")
                ),
            );
        }
        let extra: Vec<&str> = params
            .keys()
            .map(String::as_str)
            .filter(|name| !wanted.contains(name))
            .collect();
        if let (false, Some(span)) = (extra.is_empty(), raw.params.as_ref().map(Spanned::span)) {
            valid = false;
            self.refuse(
                &span,
                codes::ENDPOINT,
                format!(
                    "The params of the probe name {}, which `{endpoint}` has no parameter for.",
                    listed(&extra)
                ),
                "Take them out, or send them in `query` if they are query parameters.",
            );
        }
        valid
    }

    /// Whether the probe could write where it may not (AGENTS.md rule 2),
    /// which is then recorded as an error.
    fn writes(
        &mut self,
        raw: &raw::Probe,
        vendor: &str,
        surface: Option<&SurfaceId>,
        endpoint: Option<&Endpoint>,
        declared: &Declared,
    ) -> bool {
        let mutating = raw.mutating.as_ref().filter(|mutating| *mutating.get_ref());
        let means = "A probe like this could change data at the vendor, and Kepler writes to nothing but a sandbox, and only when told to.";
        if let (Some(endpoint), None) = (endpoint, mutating)
            && !endpoint.method.is_read_only()
        {
            self.refuse_meaning(
                &raw.endpoint.span(),
                codes::WRITES,
                format!("The probe of `{endpoint}` would write to `{vendor}`, and is not marked mutating."),
                means,
                "Probe a GET, HEAD or OPTIONS endpoint, or set `mutating = true` and aim the probe at a sandbox surface.",
            );
            return true;
        }
        let environment = surface.and_then(|surface| declared.surfaces.get(surface));
        if let (Some(mutating), Some(surface), Some(Environment::Live)) =
            (mutating, surface, environment)
        {
            self.refuse_meaning(
                &mutating.span(),
                codes::WRITES,
                format!("The probe is marked mutating and aimed at `{surface}`, whose environment is live."),
                means,
                "Aim it at a surface whose environment is `sandbox`, or take `mutating = true` out.",
            );
            return true;
        }
        false
    }

    fn consumers(
        &mut self,
        raws: Vec<raw::Consumer>,
        known: &Known<'_>,
    ) -> Option<Vec<ConsumerConfig>> {
        let mut consumers = Some(Vec::new());
        let mut seen = BTreeSet::new();
        for raw in raws {
            let repo = raw.repo.get_ref();
            let repo_valid = is_repository(repo);
            if !repo_valid {
                self.refuse(
                    &raw.repo.span(),
                    codes::NAME,
                    format!("`{repo}` is not a repository."),
                    "Name the repository as `owner/name`, such as `conversiemeester/euclid`.",
                );
            }
            let path_valid = self.glob(&raw.path, Glob::Consumer);
            if !seen.insert((repo.clone(), raw.path.get_ref().clone())) {
                self.refuse(
                    &raw.repo.span(),
                    codes::DUPLICATE,
                    format!(
                        "The consumer `{repo}` at `{}` is declared twice.",
                        raw.path.get_ref()
                    ),
                    "Merge the two into one, with the endpoints of both in `uses`.",
                );
            }
            let symbol = match &raw.symbol {
                Some(symbol) if symbol.get_ref().trim().is_empty() => {
                    self.refuse(
                        &symbol.span(),
                        codes::VALUE,
                        "The consumer's `symbol` is empty.",
                        "Name the function, type or module, or take `symbol` out.",
                    );
                    None
                }
                Some(symbol) => Some(Some(symbol.get_ref().clone())),
                None => Some(None),
            };
            let uses = self.uses(&raw.uses, known);
            let place = self.place(&raw.repo.span());
            let built = (|| {
                Some(ConsumerConfig {
                    consumer: Consumer {
                        repo: repo_valid.then(|| repo.clone())?,
                        path: path_valid.then(|| raw.path.get_ref().clone())?,
                        symbol: symbol?,
                        origin: Origin::Declared,
                    },
                    uses: uses?,
                    place,
                })
            })();
            match (built, &mut consumers) {
                (Some(consumer), Some(consumers)) => consumers.push(consumer),
                (None, _) => consumers = None,
                (Some(_), None) => {}
            }
        }
        consumers
    }

    fn uses(
        &mut self,
        raw: &Spanned<Vec<Spanned<String>>>,
        known: &Known<'_>,
    ) -> Option<BTreeSet<Use>> {
        if raw.get_ref().is_empty() {
            self.refuse(
                &raw.span(),
                codes::VALUE,
                "The consumer uses no endpoint.",
                "List the endpoints it uses, each as `vendor:METHOD /path`, such as `mollie:GET /payments/{id}`.",
            );
            return None;
        }
        let mut uses = Some(BTreeSet::new());
        for item in raw.get_ref() {
            let text = item.get_ref();
            let parsed = match text.split_once(':') {
                None => {
                    self.refuse(
                        &item.span(),
                        codes::ENDPOINT,
                        format!("`{text}` names no vendor."),
                        "Write it as `vendor:METHOD /path`, such as `mollie:GET /payments/{id}`.",
                    );
                    None
                }
                Some((vendor, endpoint)) => {
                    let endpoint = match endpoint.parse::<Endpoint>() {
                        Ok(endpoint) => Some(endpoint),
                        Err(refused) => {
                            self.refuse(
                                &item.span(),
                                codes::ENDPOINT,
                                format!("`{text}` does not name an endpoint: {}.", refused.why()),
                                "Write it as `vendor:METHOD /path`, such as `mollie:GET /payments/{id}`.",
                            );
                            None
                        }
                    };
                    let vendor = self.known_vendor(item, vendor, known, "The consumer uses");
                    vendor
                        .zip(endpoint)
                        .map(|(vendor, endpoint)| Use { vendor, endpoint })
                }
            };
            match (parsed, &mut uses) {
                (Some(entry), Some(set)) => {
                    let shown = entry.to_string();
                    if !set.insert(entry) {
                        self.refuse(
                            &item.span(),
                            codes::DUPLICATE,
                            format!("`{shown}` is listed twice in `uses`."),
                            "Remove one of the two.",
                        );
                    }
                }
                (None, _) => uses = None,
                (Some(_), None) => {}
            }
        }
        uses
    }

    fn imports(&mut self, raws: Vec<raw::Import>, known: &Known<'_>) -> Option<Vec<Import>> {
        let mut imports = Some(Vec::new());
        let mut seen = BTreeSet::new();
        for raw in raws {
            let glob_valid = self.glob(&raw.glob, Glob::Import);
            if !seen.insert(raw.glob.get_ref().clone()) {
                self.refuse(
                    &raw.glob.span(),
                    codes::DUPLICATE,
                    format!("The import `{}` is declared twice.", raw.glob.get_ref()),
                    "Merge the two into one, with the hosts of both in `vendor_by_host`.",
                );
            }
            let mut hosts = Some(BTreeMap::new());
            for (host, vendor) in &raw.vendor_by_host {
                let host_valid = is_host(host);
                if !host_valid {
                    self.refuse(
                        &vendor.span(),
                        codes::NAME,
                        format!("`{host}` is not a host."),
                        "Write the host alone, in lowercase, as a cassette records it: `api.mollie.com`, without `https://` or a path.",
                    );
                }
                let vendor =
                    self.known_vendor(vendor, vendor.get_ref(), known, "The import maps a host to");
                match (vendor.filter(|_| host_valid), &mut hosts) {
                    (Some(vendor), Some(hosts)) => {
                        hosts.insert(host.clone(), vendor);
                    }
                    (None, _) => hosts = None,
                    (Some(_), None) => {}
                }
            }
            let place = self.place(&raw.glob.span());
            match (glob_valid, hosts, &mut imports) {
                (true, Some(vendor_by_host), Some(imports)) => imports.push(Import {
                    glob: raw.glob.into_inner(),
                    vendor_by_host,
                    place,
                }),
                (true, Some(_), None) => {}
                _ => imports = None,
            }
        }
        imports
    }

    /// The vendor `text` names, where it is a declared one.
    fn known_vendor<T>(
        &mut self,
        at: &Spanned<T>,
        text: &str,
        known: &Known<'_>,
        lead: &str,
    ) -> Option<VendorId> {
        match VendorId::new(text) {
            Ok(id) if known.ids.contains(&id) => Some(id),
            // Declared, but refused where it is declared: said there.
            _ if known.texts.contains(text) => None,
            _ => {
                let list: Vec<&str> = known.texts.iter().map(String::as_str).collect();
                self.refuse(
                    &at.span(),
                    codes::UNKNOWN,
                    format!("{lead} `{text}`, which is no declared vendor."),
                    if list.is_empty() {
                        format!("Declare `{text}` as a `[[vendor]]`.")
                    } else {
                        format!(
                            "Name one of {}, or declare `{text}` as a `[[vendor]]`.",
                            listed(&list)
                        )
                    },
                );
                None
            }
        }
    }

    /// A name of the kind `make` makes, or why it is not one.
    fn name<T>(
        &mut self,
        raw: &Spanned<String>,
        make: impl FnOnce(String) -> Result<T, InvalidName>,
        rule: &str,
    ) -> Option<T> {
        match make(raw.get_ref().clone()) {
            Ok(name) => Some(name),
            Err(refused) => {
                self.refuse(&raw.span(), codes::NAME, format!("{refused}."), rule);
                None
            }
        }
    }

    /// Whether `raw` is a URL of the kind `kind`; `what` leads the error.
    fn url(&mut self, raw: &Spanned<String>, what: &str, kind: Url) -> Option<()> {
        let text = raw.get_ref();
        let refused = match (url::Url::parse(text), kind) {
            (Err(error), _) => Some((
                format!("{what} `{text}` is not a URL: {error}."),
                "Write an absolute URL, such as `https://api.example.com/v2`.",
            )),
            (Ok(url), _) if !matches!(url.scheme(), "http" | "https") => Some((
                format!("{what} `{text}` is not an http or https URL."),
                "Write an https URL.",
            )),
            (Ok(url), _) if url.host_str().is_none_or(str::is_empty) => Some((
                format!("{what} `{text}` names no host."),
                "Write the URL with its host, such as `https://api.example.com/v2`.",
            )),
            (Ok(url), _) if !url.username().is_empty() || url.password().is_some() => Some((
                format!("{what} `{text}` holds a user or a password."),
                "Take the credential out of the URL, and name the secret that holds it in the surface's `auth`.",
            )),
            (Ok(url), Url::Base { internal: false }) if url.scheme() == "http" => Some((
                format!(
                    "{what} `{text}` is plain http, which would send the credential in the clear."
                ),
                "Use https, or set `internal = true` if the surface is on your own network.",
            )),
            (Ok(url), Url::Base { .. }) if url.query().is_some() || url.fragment().is_some() => {
                Some((
                    format!("{what} `{text}` has a query or a fragment."),
                    "Give the base alone; a probe's query goes in its `query`.",
                ))
            }
            (Ok(_), Url::Base { .. }) if text.ends_with('/') => Some((
                format!("{what} `{text}` ends with `/`, and every path template starts with one."),
                "Take the trailing `/` out.",
            )),
            (Ok(_), _) => None,
        };
        match refused {
            Some((message, todo)) => {
                self.refuse(&raw.span(), codes::URL, message, todo);
                None
            }
            None => Some(()),
        }
    }

    /// Whether `raw` is a glob of the kind `kind`.
    fn glob(&mut self, raw: &Spanned<String>, kind: Glob) -> bool {
        let text = raw.get_ref();
        let (what, todo) = match kind {
            Glob::Import => (
                "The import's glob",
                "Write it relative to the directory kepler.toml is in, such as `../euclid/packages/**/__cassettes__/*.json`.",
            ),
            Glob::Consumer => (
                "The consumer's path",
                "Write it relative to the root of its repository, such as `packages/integrations/checkout-*/src`.",
            ),
        };
        let why = if text.trim().is_empty() {
            Some("is empty".to_owned())
        } else if is_absolute(text) {
            Some("is an absolute path, which names one machine".to_owned())
        } else if kind == Glob::Consumer && text.split(['/', '\\']).any(|part| part == "..") {
            Some("leaves its repository through `..`".to_owned())
        } else {
            glob::Pattern::new(text).err().map(|error| {
                format!(
                    "is not a glob: {} at character {}",
                    error.msg,
                    error.pos + 1
                )
            })
        };
        match why {
            Some(why) => {
                self.refuse(
                    &raw.span(),
                    codes::GLOB,
                    format!("{what} `{text}` {why}."),
                    todo,
                );
                false
            }
            None => true,
        }
    }
}

/// Every item of a list, or `None` once one of them was refused.
struct Gathered<T>(Option<Vec<T>>);

impl<T> Default for Gathered<T> {
    fn default() -> Self {
        Self(Some(Vec::new()))
    }
}

impl<T> Gathered<T> {
    fn add(&mut self, item: Option<T>) {
        match (item, &mut self.0) {
            (Some(item), Some(items)) => items.push(item),
            (None, _) => self.0 = None,
            (Some(_), None) => {}
        }
    }

    fn done(self) -> Option<Vec<T>> {
        self.0
    }
}

/// The vendors a reference may name.
struct Known<'a> {
    ids: &'a BTreeSet<VendorId>,
    /// Every vendor id as written, valid or not.
    texts: &'a BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Url {
    /// A surface's base.
    Base { internal: bool },
    /// Any other page: documentation, a changelog, a status page, a spec.
    Page,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Glob {
    Import,
    Consumer,
}

const VENDOR_ID_RULE: &str = "Rename it to 1 to 64 lowercase ASCII letters, digits, `-` and `_`, starting with a letter or a digit, such as `mollie`.";
const SURFACE_ID_RULE: &str = "Rename it to 1 to 64 lowercase ASCII letters, digits, `-` and `_`, starting with a letter or a digit, such as `sandbox`.";
const SECRET_NAME_RULE: &str = "Name the secret as an environment variable is named: ASCII letters, digits and `_`, not starting with a digit, such as `MOLLIE_TEST_KEY`. Never write the secret's value here.";

/// What to do about a key or a value of the wrong shape, from the
/// message serde gave.
fn shape_todo(message: &str) -> &'static str {
    if message.starts_with("unknown field") {
        "Take the key out, or correct its name to one the message lists; SPEC 3.3 lists every key."
    } else if message.starts_with("missing field") {
        "Add the key the message names."
    } else if message.starts_with("invalid type") {
        "Write the value as the type the message expects, such as a string in quotes."
    } else {
        "Correct the value as the message says; SPEC 3.3 lists every key and its type."
    }
}

/// `message` as a sentence: a capital first, a full stop last.
fn sentence(message: &str) -> String {
    let message = message.trim().trim_end_matches('.');
    let mut chars = message.chars();
    let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
    format!("{}{}.", first.unwrap_or_default(), chars.as_str())
}

/// `a`, `a` and `b`, or `a`, `b` and `c`, each in backticks.
fn listed(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// Whether `text` is an absolute path on any platform.
fn is_absolute(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.starts_with(['/', '\\'])
        || matches!(bytes, [drive, b':', ..] if drive.is_ascii_alphabetic())
}

/// Whether `byte` may be in an HTTP header's name (RFC 9110 `tchar`).
const fn is_token_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

/// Whether `text` is `owner/name`, as GitHub names a repository.
fn is_repository(text: &str) -> bool {
    let part = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    };
    text.split_once('/')
        .is_some_and(|(owner, name)| part(owner) && part(name))
}

/// Whether `text` is a host as a cassette records it: lowercase DNS labels,
/// and a port where there is one.
fn is_host(text: &str) -> bool {
    let (name, port) = match text.rsplit_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (text, None),
    };
    let port_valid = port.is_none_or(|port| port.parse::<u16>().is_ok_and(|port| port > 0));
    let label = |label: &str| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };
    port_valid && !name.is_empty() && name.len() <= 253 && name.split('.').all(label)
}

#[cfg(test)]
mod tests;
