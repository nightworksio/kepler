use super::*;

fn endpoint(text: &str) -> Endpoint {
    text.parse().unwrap()
}

fn vendor(text: &str) -> VendorId {
    VendorId::new(text).unwrap()
}

fn run_id(text: &str) -> RunId {
    RunId::new(text).unwrap()
}

#[test]
fn every_file_is_where_spec_3_8_puts_it() {
    let mollie = vendor("mollie");
    let run = run_id("20261205T050000Z");
    let paths = [
        shape(
            &mollie,
            &endpoint("GET /payments/{id}"),
            StatusClass::Success,
        )
        .unwrap(),
        cassette(&mollie, Month::new(2026, 12).unwrap(), &run),
        spec(&mollie, &SpecVersion::new("2026-12-05").unwrap()),
        cursors(&mollie),
        templates(),
        findings(),
        self::run(&run),
    ];
    let written: Vec<String> = paths.iter().map(ToString::to_string).collect();
    assert_eq!(
        written,
        [
            "shapes/mollie/GET +payments+{id}/2xx.json",
            "cassettes/mollie/2026-12/20261205T050000Z.json",
            "specs/mollie/2026-12-05.json",
            "signals/mollie/cursors.json",
            "templates.toml",
            "findings.json",
            "runs/20261205T050000Z.json",
        ]
    );
    for path in &paths {
        assert!(path.segments().all(is_safe_segment), "{path}");
    }
    assert_eq!(paths[0].name(), "2xx.json");
}

#[test]
fn a_path_is_under_its_root_one_segment_at_a_time() {
    let path = shape(
        &vendor("x"),
        &endpoint("GET /a/b"),
        StatusClass::ClientError,
    )
    .unwrap();
    let under = path.under(Path::new("/repo/.kepler"));
    let parts: Vec<String> = under
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    assert_eq!(parts.last().map(String::as_str), Some("4xx.json"));
    assert!(parts.iter().any(|part| part == "GET +a+b"), "{parts:?}");
}

#[test]
fn an_endpoint_directory_is_readable_and_reads_back() {
    for (text, directory) in [
        ("GET /", "GET +"),
        ("GET /payments", "GET +payments"),
        ("GET /payments/{id}", "GET +payments+{id}"),
        (
            "DELETE /guilds/{guild_id}/members/{user_id}",
            "DELETE +guilds+{guild_id}+members+{user_id}",
        ),
        ("GET /users/@me", "GET +users+@me"),
        ("GET /v2.1/items.json", "GET +v2.1+items.json"),
        ("GET /a.", "GET +a%2E"),
        ("GET /a+b", "GET +a%2Bb"),
        ("GET /100%", "GET +100%25"),
        ("GET /a:b*c|d", "GET +a%3Ab%2Ac%7Cd"),
        ("GET /a\\b", "GET +a%5Cb"),
        ("GET /..", "GET +.%2E"),
        ("GET /stra\u{df}e", "GET +stra%C3%9Fe"),
        ("POST /x/", "POST +x+"),
    ] {
        let endpoint = endpoint(text);
        assert_eq!(endpoint_directory(&endpoint).unwrap(), directory, "{text}");
        assert_eq!(
            endpoint_of_directory(directory),
            Some(endpoint),
            "{directory}"
        );
        assert!(is_safe_segment(directory), "{directory}");
    }
}

/// Every character a template may hold, at the start, the middle and the
/// end, alone and next to each other: the directory is safe and reads back
/// to the one endpoint, and no two endpoints share a directory.
#[test]
fn the_mapping_is_safe_and_one_to_one_for_every_character() {
    let characters: Vec<char> = (0x21_u32..0x300)
        .chain([0x2028, 0xfeff, 0x1f600])
        .filter_map(char::from_u32)
        .filter(|c| !c.is_whitespace() && !matches!(c, '?' | '#' | '{' | '}'))
        .collect();
    let mut templates = vec!["/".to_owned(), "/{id}".to_owned(), "/{a}.{b}".to_owned()];
    for &c in &characters {
        templates.push(format!("/{c}"));
        templates.push(format!("/a{c}b/"));
        templates.push(format!("/x/{c}{c}"));
        templates.push(format!("/{c}/{{id}}"));
    }
    for pair in characters.windows(2) {
        if let [one, two] = pair {
            templates.push(format!("/{one}{two}"));
        }
    }
    let mut seen = std::collections::BTreeMap::new();
    for template in templates {
        let Ok(path) = PathTemplate::new(template.clone()) else {
            continue;
        };
        for method in Method::ALL {
            let endpoint = Endpoint::new(method, path.clone());
            let directory = endpoint_directory(&endpoint).unwrap();
            assert!(is_safe_segment(&directory), "{template:?} -> {directory:?}");
            assert_eq!(
                endpoint_of_directory(&directory).as_ref(),
                Some(&endpoint),
                "{directory:?}"
            );
            if let Some(other) = seen.insert(directory.clone(), endpoint.clone()) {
                assert_eq!(other, endpoint, "two endpoints share {directory:?}");
            }
        }
    }
    assert!(seen.len() > 5_000, "{}", seen.len());
}

#[test]
fn a_name_the_encoder_does_not_write_is_no_endpoint() {
    for name in [
        "",
        "GET",
        "GET payments",
        "get +payments",
        "TRACE +x",
        "GET +%41",
        "GET +%2e",
        "GET +a%2",
        "GET +a%ZZ",
        "GET +a b",
        "GET +a:b",
        "GET +a.",
        "GET +%FF",
        "GET +{",
        "GET  +a",
        "GET +a/b",
        ".DS_Store",
    ] {
        assert_eq!(endpoint_of_directory(name), None, "{name:?}");
    }
}

#[test]
fn a_template_too_long_for_a_file_name_is_refused() {
    let longest = format!("/{}", "a".repeat(LONGEST_SEGMENT - "GET +".len()));
    assert!(endpoint_directory(&endpoint(&format!("GET {longest}"))).is_ok());
    let refused = endpoint_directory(&endpoint(&format!("GET {longest}a"))).unwrap_err();
    assert_eq!(refused.length, LONGEST_SEGMENT + 1);
    assert!(refused.to_string().contains("at most 255"), "{refused}");
    let escaped = format!("GET /{}", "\u{e9}".repeat(50));
    assert!(
        endpoint_directory(&endpoint(&escaped)).is_err(),
        "300 bytes once escaped"
    );
}

#[test]
fn an_unsafe_segment_is_told_apart() {
    for unsafe_one in [
        "",
        ".",
        "..",
        "a/b",
        "a\\b",
        "a:b",
        "a.",
        "a ",
        "a\u{1}",
        "stra\u{df}e",
        "a*",
        "a?",
        "<a>",
        "a|b",
        "\"a\"",
    ] {
        assert!(!is_safe_segment(unsafe_one), "{unsafe_one:?}");
    }
    assert!(!is_safe_segment(&"a".repeat(256)));
    for safe in ["a", "GET +a+{id}", ".hidden", "2026-12", "a.json"] {
        assert!(is_safe_segment(safe), "{safe:?}");
    }
}

#[test]
fn a_month_is_written_yyyy_mm_and_read_only_so() {
    let month = Month::new(2026, 3).unwrap();
    assert_eq!(month.to_string(), "2026-03");
    assert_eq!(Month::parse("2026-03"), Some(month));
    for bad in [
        "2026-3",
        "2026-13",
        "2026-00",
        "26-03",
        "2026_03",
        "2026-03-01",
        "+026-03",
        "abcd-ef",
    ] {
        assert_eq!(Month::parse(bad), None, "{bad:?}");
    }
    assert_eq!(Month::new(2026, 0), None);
    assert_eq!(Month::new(-1, 1), None);
}

#[test]
fn a_month_is_taken_in_utc() {
    let late = "2026-11-30T23:59:59-01:00".parse().unwrap();
    assert_eq!(Month::of(late), Month::new(2026, 12).unwrap());
    let early = "2027-01-01T00:30:00+01:00".parse().unwrap();
    assert_eq!(Month::of(early), Month::new(2026, 12).unwrap());
}

#[test]
fn rotation_keeps_three_months_before_the_current_one() {
    for (now, oldest) in [
        ("2026-12-05T00:00:00Z", (2026, 9)),
        ("2026-12-31T23:59:59Z", (2026, 9)),
        ("2027-01-01T00:00:00Z", (2026, 10)),
        ("2027-03-15T12:00:00Z", (2026, 12)),
        ("2027-04-01T00:00:00Z", (2027, 1)),
    ] {
        let (year, month) = oldest;
        assert_eq!(
            Month::oldest_kept(now.parse().unwrap()),
            Month::new(year, month).unwrap(),
            "{now}"
        );
    }
}

#[test]
fn a_spec_version_is_a_file_name() {
    for good in ["2026-12-05", "v2.4.1", "1", "a_b"] {
        assert_eq!(SpecVersion::new(good).unwrap().as_str(), good);
    }
    for bad in ["", ".hidden", "-x", "a/b", "a b", "a:b", &"a".repeat(65)] {
        assert_eq!(SpecVersion::new(bad), None, "{bad:?}");
    }
}
