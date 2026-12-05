//! The tests of reading and validating `kepler.toml`.

use kepler_model::{Auth, Environment, Method, Origin, Registry, SignalSource};
use lunarlight_doctor::Status;

use super::*;

/// The example of SPEC 3.3, as SPEC.md writes it: the format is the one
/// the spec shows, and the two cannot drift apart.
fn spec_example() -> &'static str {
    let spec = include_str!("../../../../SPEC.md");
    let section = spec
        .split_once("### 3.3 `kepler.toml`")
        .expect("SPEC.md has section 3.3")
        .1;
    let block = section
        .split_once("```toml\n")
        .expect("section 3.3 has a TOML example")
        .1;
    block.split_once("```").expect("the example ends").0
}

/// Every error `text` has, as `line:column code what`.
fn refused(text: &str) -> Vec<String> {
    let invalid = parse("kepler.toml", text).expect_err("the file is refused");
    invalid
        .errors()
        .iter()
        .map(|error| {
            format!(
                "{} {} {}",
                error.place(),
                error.problem().code(),
                error.problem().what()
            )
        })
        .collect()
}

const VENDOR: &str = r#"
[[vendor]]
id = "mollie"

  [[vendor.surface]]
  id = "sandbox"
  base = "https://api.mollie.com/v2"
  environment = "sandbox"
  auth = { scheme = "bearer", secret = "MOLLIE_TEST_KEY" }

  [[vendor.surface]]
  id = "live"
  base = "https://api.mollie.com/v2"
  environment = "live"

  [[vendor.endpoint]]
  path = "/payments/{id}"
  method = "GET"

  [[vendor.endpoint]]
  path = "/payments"
  method = "POST"
"#;

#[test]
fn the_example_of_spec_3_3_is_valid() {
    let config = parse("kepler.toml", spec_example()).unwrap();
    assert_eq!(config.file(), "kepler.toml");
    assert_eq!(config.settings.store, ".kepler");
    assert_eq!(config.settings.schedule.as_str(), "0 5 * * *");

    let [mollie] = config.vendors.as_slice() else {
        panic!("one vendor")
    };
    assert_eq!(mollie.id.as_str(), "mollie");
    assert_eq!(mollie.docs.as_deref(), Some("https://docs.mollie.com"));
    let [sandbox] = mollie.surfaces.as_slice() else {
        panic!("one surface")
    };
    assert_eq!(sandbox.surface.environment, Environment::Sandbox);
    assert!(!sandbox.internal);
    assert!(matches!(
        &sandbox.surface.auth,
        Some(Auth::Bearer { secret }) if secret.as_str() == "MOLLIE_TEST_KEY"
    ));
    let [probe] = mollie.probes.as_slice() else {
        panic!("one probe")
    };
    assert_eq!(probe.endpoint.to_string(), "GET /payments");
    assert_eq!(probe.query.get("limit").map(String::as_str), Some("5"));
    assert_eq!(probe.every.map(Every::as_secs), Some(86_400));
    assert!(!probe.mutating);
    assert_eq!(mollie.signals.len(), 3);
    assert!(mollie.signals.contains(&SignalSource::Sdk {
        registry: Registry::Packagist,
        package: "mollie/mollie-api-php".to_owned(),
    }));

    let [consumer] = config.consumers.as_slice() else {
        panic!("one consumer")
    };
    assert_eq!(consumer.consumer.origin, Origin::Declared);
    assert_eq!(
        consumer
            .uses
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>(),
        ["mollie:GET /payments/{id}"]
    );
    let [import] = config.imports.as_slice() else {
        panic!("one import")
    };
    assert_eq!(
        import
            .vendor_by_host
            .get("api.mollie.com")
            .map(VendorId::as_str),
        Some("mollie")
    );

    // The model's vendor holds what the file declares of it.
    let vendor = mollie.vendor();
    assert_eq!(vendor.surfaces.len(), 1);
    assert_eq!(vendor.endpoints.len(), 2);
}

#[test]
fn an_empty_file_is_valid_and_takes_the_defaults() {
    let config = parse("kepler.toml", "").unwrap();
    assert_eq!(config.settings, Settings::default());
    assert_eq!(config.vendors.len(), 0);
}

#[test]
fn a_syntax_error_names_its_line_and_column() {
    let errors = refused("[kepler]\nstore = \".kepler\"\nschedule = \n");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with("3:12 KEPLER-C001 kepler.toml is not TOML here"),
        "{errors:?}"
    );
}

#[test]
fn an_unknown_key_is_refused_where_it_is() {
    let text = format!(
        "{VENDOR}\n  [[vendor.probe]]\n  surface = \"sandbox\"\n  endpoint = \"GET /payments/{{id}}\"\n  interval = \"1d\"\n"
    );
    let invalid = parse("kepler.toml", &text).unwrap_err();
    let [error] = invalid.errors() else {
        panic!("one error: {invalid}")
    };
    assert_eq!(error.problem().code(), codes::SHAPE);
    assert!(
        error
            .problem()
            .what()
            .starts_with("Unknown field `interval`"),
        "{invalid}"
    );
    assert!(
        error.problem().todo().contains("Take the key out"),
        "{invalid}"
    );
    assert_eq!(error.place(), Place::new(27, 3));
}

#[test]
fn a_misspelt_table_is_refused() {
    let errors = refused("[[vendors]]\nid = \"mollie\"\n");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].contains("KEPLER-C002 Unknown field `vendors`"),
        "{errors:?}"
    );
}

#[test]
fn every_rule_that_is_broken_is_reported_at_once_in_the_order_of_the_file() {
    let text = r#"[kepler]
store = "/var/kepler"
schedule = "0 25 * * *"

[[vendor]]
id = "Mollie"

[[vendor]]
id = "mollie"
docs = "docs.mollie.com"

  [[vendor.surface]]
  id = "sandbox"
  base = "http://api.mollie.com/v2/"
  environment = "staging"
  auth = { scheme = "bearer", secret = "MOLLIE-KEY" }

  [[vendor.surface]]
  id = "sandbox"
  base = "https://user:pw@api.mollie.com"
  environment = "live"

  [[vendor.endpoint]]
  path = "payments"
  method = "get"

  [[vendor.probe]]
  surface = "staging"
  endpoint = "GET /refunds"
  every = "daily"

  [[vendor.signal]]
  kind = "sdk"
  registry = "maven"
  url = "https://example.com"

[[consumer]]
repo = "euclid"
path = "/abs/src"
uses = ["stripe:GET /charges", "mollie GET /x"]

[[import]]
glob = "cassettes/[*.json"
vendor_by_host = { "https://api.mollie.com" = "mollie", "api.stripe.com" = "stripe" }
"#;
    let errors = refused(text);
    let expected = [
        "2:9 KEPLER-C007 The store `/var/kepler` is not a relative path.",
        "3:12 KEPLER-C007 The schedule `0 25 * * *` is not a cron expression: the hour `25` holds `25`, which is not from 0 to 23.",
        "6:6 KEPLER-C003 `Mollie` is not a valid vendor id: it must start with a lowercase ASCII letter or a digit.",
        "10:8 KEPLER-C005 The docs URL `docs.mollie.com` is not a URL: relative URL without a base.",
        "14:10 KEPLER-C005 The base `http://api.mollie.com/v2/` is plain http, which would send the credential in the clear.",
        "15:17 KEPLER-C007 The environment `staging` is neither `live` nor `sandbox`.",
        "16:40 KEPLER-C003 `MOLLIE-KEY` is not a valid secret name: it may hold only ASCII letters, digits and `_`.",
        "19:8 KEPLER-C008 The vendor `mollie` declares the surface `sandbox` twice.",
        "20:10 KEPLER-C005 The base `https://user:pw@api.mollie.com` holds a user or a password.",
        "24:10 KEPLER-C004 `payments` is not a path template: a path template starts with `/`.",
        "25:12 KEPLER-C004 `get` is not a method: the method is not one of GET, HEAD, POST, PUT, PATCH, DELETE and OPTIONS, written in capitals.",
        "28:13 KEPLER-C009 The probe is aimed at `staging`, which is no surface of `mollie`.",
        "30:11 KEPLER-C007 `daily` is not an interval: an interval is a whole number and one of the units s, m, h, d and w, such as `1d`.",
        "33:10 KEPLER-C002 The `sdk` signal has no `package`.",
        "35:9 KEPLER-C002 A `sdk` signal takes no `url`.",
        "38:8 KEPLER-C003 `euclid` is not a repository.",
        "39:8 KEPLER-C006 The consumer's path `/abs/src` is an absolute path, which names one machine.",
        "40:9 KEPLER-C009 The consumer uses `stripe`, which is no declared vendor.",
        "40:32 KEPLER-C004 `mollie GET /x` names no vendor.",
        "43:8 KEPLER-C006 The import's glob `cassettes/[*.json` is not a glob: invalid range pattern at character 11.",
        "44:47 KEPLER-C003 `https://api.mollie.com` is not a host.",
        "44:76 KEPLER-C009 The import maps a host to `stripe`, which is no declared vendor.",
    ];
    assert_eq!(errors, expected, "\n{}", errors.join("\n"));
}

#[test]
fn every_error_says_what_to_do_and_what_it_means() {
    let invalid = parse("kepler.toml", "[[vendor]]\nid = \"Mollie\"\n").unwrap_err();
    let [error] = invalid.errors() else {
        panic!("one error")
    };
    assert_eq!(error.problem().means(), RUNS_NOTHING);
    assert!(
        error
            .problem()
            .todo()
            .starts_with("Rename it to 1 to 64 lowercase")
    );
    assert_eq!(
        error.to_string(),
        "kepler.toml:2:6: KEPLER-C003: `Mollie` is not a valid vendor id: it must start with a lowercase ASCII letter or a digit. Rename it to 1 to 64 lowercase ASCII letters, digits, `-` and `_`, starting with a letter or a digit, such as `mollie`."
    );
    let finding = error.finding();
    assert_eq!(finding.status(), Status::Fail);
    let location = finding.location().unwrap();
    assert_eq!(location.to_string(), "kepler.toml:2:6");
}

#[test]
fn a_probe_is_read_only_unless_it_is_mutating_on_a_sandbox() {
    let probe = |surface: &str, endpoint: &str, mutating: &str| {
        format!(
            "{VENDOR}\n  [[vendor.probe]]\n  surface = \"{surface}\"\n  endpoint = \"{endpoint}\"\n  params = {{ id = \"tr_1\" }}\n{mutating}"
        )
    };
    let reads = probe("live", "GET /payments/{id}", "");
    assert!(parse("kepler.toml", &reads).is_ok());

    let writes = probe("sandbox", "POST /payments", "");
    let errors = refused(&writes);
    assert!(errors.iter().any(|error| error.contains("KEPLER-C010 The probe of `POST /payments` would write to `mollie`, and is not marked mutating.")), "{errors:?}");

    let live = probe("live", "POST /payments", "  mutating = true\n");
    let errors = refused(&live);
    assert!(
        errors.iter().any(|error| error.starts_with("28:14 KEPLER-C010 The probe is marked mutating and aimed at `live`, whose environment is live.")),
        "{errors:?}"
    );

    let sandbox = format!(
        "{VENDOR}\n  [[vendor.probe]]\n  surface = \"sandbox\"\n  endpoint = \"POST /payments\"\n  mutating = true\n"
    );
    let config = parse("kepler.toml", &sandbox).unwrap();
    let probe = &config.vendors[0].probes[0];
    assert!(probe.mutating);
    assert_eq!(probe.endpoint.method, Method::Post);
}

#[test]
fn a_probe_names_a_declared_endpoint_and_fills_each_parameter() {
    let probe = |endpoint: &str, params: &str| {
        format!(
            "{VENDOR}\n  [[vendor.probe]]\n  surface = \"sandbox\"\n  endpoint = \"{endpoint}\"\n{params}"
        )
    };
    let errors = refused(&probe("GET /refunds", ""));
    assert_eq!(
        errors,
        ["26:14 KEPLER-C009 The probe asks `GET /refunds`, which `mollie` does not declare."]
    );
    let errors = refused(&probe("GET /payments/{id}", ""));
    assert_eq!(
        errors,
        ["26:14 KEPLER-C004 The probe of `GET /payments/{id}` gives no value for `id`."]
    );
    let errors = refused(&probe(
        "GET /payments/{id}",
        "  params = { id = \"tr_1\", page = \"2\" }\n",
    ));
    assert_eq!(
        errors,
        [
            "27:12 KEPLER-C004 The params of the probe name `page`, which `GET /payments/{id}` has no parameter for."
        ]
    );
    let config = parse(
        "kepler.toml",
        &probe("GET /payments/{id}", "  params = { id = \"tr_1\" }\n"),
    )
    .unwrap();
    assert_eq!(
        config.vendors[0].probes[0]
            .params
            .get("id")
            .map(String::as_str),
        Some("tr_1")
    );
}

#[test]
fn an_internal_surface_may_be_plain_http_and_reach_inward() {
    let text = r#"
[[vendor]]
id = "sonarr"

  [[vendor.surface]]
  id = "local"
  base = "http://localhost:8989/api/v3"
  environment = "live"
  internal = true
  auth = { scheme = "header", header = "X-Api-Key", secret = "SONARR_API_KEY" }
"#;
    let config = parse("kepler.toml", text).unwrap();
    let surface = &config.vendors[0].surfaces[0];
    assert!(surface.internal);
    assert_eq!(
        surface.policy(),
        lunarlight_egress::Policy::STANDARD.internal_allowed()
    );
    assert_eq!(surface.place, Place::new(6, 8));
    assert_eq!(surface.auth_place, Some(Place::new(10, 62)));
    assert!(matches!(
        &surface.surface.auth,
        Some(Auth::Header { header, .. }) if header == "X-Api-Key"
    ));
}

#[test]
fn an_auth_scheme_takes_its_own_keys() {
    let surface = |auth: &str| {
        format!(
            "[[vendor]]\nid = \"x\"\n[[vendor.surface]]\nid = \"s\"\nbase = \"https://x.example\"\nenvironment = \"live\"\nauth = {auth}\n"
        )
    };
    assert_eq!(
        refused(&surface(r#"{ scheme = "header", secret = "K" }"#)),
        ["7:19 KEPLER-C002 The auth scheme `header` names no header."]
    );
    assert_eq!(
        refused(&surface(
            r#"{ scheme = "bearer", secret = "K", header = "X-Key" }"#
        )),
        ["7:52 KEPLER-C002 The auth scheme `bearer` takes no `header`."]
    );
    assert_eq!(
        refused(&surface(r#"{ scheme = "oauth", secret = "K" }"#)),
        ["7:19 KEPLER-C007 The auth scheme `oauth` is not one Kepler knows."]
    );
    assert_eq!(
        refused(&surface(
            r#"{ scheme = "header", header = "X Key", secret = "K" }"#
        )),
        ["7:38 KEPLER-C003 `X Key` is not a header name."]
    );
    assert_eq!(
        refused(&surface(
            r#"{ scheme = "bearer", secret = "K", value = "x" }"#
        ))
        .len(),
        1
    );
}

#[test]
fn duplicates_are_refused() {
    let text = r#"
[[vendor]]
id = "x"
  [[vendor.endpoint]]
  path = "/a"
  method = "GET"
  [[vendor.endpoint]]
  path = "/a"
  method = "GET"
  enum_like = ["status", "status"]
  [[vendor.signal]]
  kind = "status"
  url = "https://status.x.example"
  [[vendor.signal]]
  kind = "status"
  url = "https://status.x.example"

[[vendor]]
id = "x"

[[consumer]]
repo = "o/r"
path = "src"
uses = ["x:GET /a", "x:GET /a"]

[[import]]
glob = "*.json"
[[import]]
glob = "*.json"
"#;
    let errors = refused(text);
    assert_eq!(
        errors,
        [
            "8:10 KEPLER-C008 The vendor `x` declares the endpoint `GET /a` twice.",
            "10:26 KEPLER-C008 The field `status` is listed twice in `enum_like`.",
            "15:10 KEPLER-C008 The vendor `x` declares the same signal source twice.",
            "19:6 KEPLER-C008 The vendor `x` is declared twice.",
            "24:21 KEPLER-C008 `x:GET /a` is listed twice in `uses`.",
            "29:8 KEPLER-C008 The import `*.json` is declared twice.",
        ],
        "\n{}",
        errors.join("\n")
    );
}

#[test]
fn a_signal_takes_the_keys_of_its_kind() {
    let signal = |body: &str| format!("[[vendor]]\nid = \"x\"\n[[vendor.signal]]\n{body}\n");
    let config = parse(
        "kepler.toml",
        &signal("kind = \"changelog\"\nurl = \"https://x.example/changelog\"\nselect = \"main article\""),
    )
    .unwrap();
    assert_eq!(
        config.vendors[0].signals,
        [SignalSource::Changelog {
            url: "https://x.example/changelog".to_owned(),
            select: Some("main article".to_owned()),
        }]
    );
    assert_eq!(
        refused(&signal("kind = \"rss\"\nurl = \"https://x.example\"")),
        ["4:8 KEPLER-C007 The signal kind `rss` is not one Kepler knows."]
    );
    assert_eq!(
        refused(&signal(
            "kind = \"spec\"\nurl = \"https://x.example\"\nselect = \"main\""
        )),
        ["6:10 KEPLER-C002 A `spec` signal takes no `select`."]
    );
    assert_eq!(
        refused(&signal(
            "kind = \"sdk\"\nregistry = \"github\"\npackage = \"mollie\""
        )),
        ["6:11 KEPLER-C003 `mollie` is not a package name."]
    );
    assert_eq!(
        refused(&signal(
            "kind = \"changelog\"\nurl = \"https://x.example\"\nselect = \" \""
        )),
        ["6:10 KEPLER-C007 The `select` of the changelog is empty."]
    );
}

#[test]
fn a_consumer_path_stays_in_its_repository() {
    let consumer = |path: &str| {
        format!(
            "[[vendor]]\nid = \"x\"\n[[consumer]]\nrepo = \"o/r\"\npath = \"{path}\"\nuses = [\"x:GET /a\"]\n"
        )
    };
    assert!(parse("kepler.toml", &consumer("packages/*/src")).is_ok());
    assert_eq!(
        refused(&consumer("../other/src")),
        ["5:8 KEPLER-C006 The consumer's path `../other/src` leaves its repository through `..`."]
    );
    assert_eq!(
        refused(
            "[[vendor]]\nid = \"x\"\n[[consumer]]\nrepo = \"o/r\"\npath = \"src\"\nuses = []\n"
        ),
        ["6:8 KEPLER-C007 The consumer uses no endpoint."]
    );
}

#[test]
fn an_import_may_reach_beside_the_repository() {
    let text = "[[vendor]]\nid = \"mollie\"\n[[import]]\nglob = \"../euclid/**/__cassettes__/*.json\"\nvendor_by_host = { \"api.mollie.com\" = \"mollie\", \"localhost:8989\" = \"mollie\" }\n";
    let config = parse("kepler.toml", text).unwrap();
    assert_eq!(config.imports[0].vendor_by_host.len(), 2);
    assert_eq!(config.imports[0].place, Place::new(4, 8));
}

#[test]
fn the_same_text_reads_the_same_every_time() {
    let text = spec_example();
    assert_eq!(parse("kepler.toml", text), parse("kepler.toml", text));
}

#[test]
fn hosts_repositories_and_absolute_paths_are_told_apart() {
    for good in [
        "api.mollie.com",
        "localhost",
        "localhost:8989",
        "10.0.0.2",
        "a-b.c",
    ] {
        assert!(is_host(good), "{good}");
    }
    for bad in [
        "",
        "API.mollie.com",
        "https://x",
        "x/y",
        "x:0",
        "x:port",
        "-x.com",
        "a..b",
    ] {
        assert!(!is_host(bad), "{bad}");
    }
    for good in ["o/r", "conversiemeester/euclid", "a.b/c-d_e"] {
        assert!(is_repository(good), "{good}");
    }
    for bad in ["", "o", "o/", "/r", "o/r/s", "../r", "o r/x"] {
        assert!(!is_repository(bad), "{bad}");
    }
    for absolute in ["/x", "\\x", "C:\\x", "c:/x"] {
        assert!(is_absolute(absolute), "{absolute}");
    }
    assert!(!is_absolute("../x"));
}
