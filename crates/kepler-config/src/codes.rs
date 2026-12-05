//! The codes of every problem this crate raises.
//!
//! Each is declared once, here, with what the error index publishes about
//! it. A code is never removed and never given to another problem: one that
//! stops being raised is marked `retired`. `errors.json` and `ERRORS.md`, at
//! the root of the repository, are the published index, and a test holds
//! them to this list (`just errors` rewrites them).

lunarlight_problem::codes! {
    index: "https://github.com/nightworksio/kepler/blob/main/ERRORS.md",
    SYNTAX = "KEPLER-C001" {
        status: 422,
        title: "kepler.toml is not TOML",
        docs: "The file breaks the TOML syntax at the line and column given, so nothing in it was read. Correct it there; the message says what the reader expected.",
    },
    SHAPE = "KEPLER-C002" {
        status: 422,
        title: "A key or value of kepler.toml is not one Kepler knows",
        docs: "A key is unknown or misspelt, a required key is missing, or a value has the wrong type. Every key Kepler reads is listed in SPEC 3.3; nothing else is accepted, so a typo is never silently ignored.",
    },
    NAME = "KEPLER-C003" {
        status: 422,
        title: "An id or a name breaks its rule",
        docs: "Vendor and surface ids are 1 to 64 lowercase ASCII letters, digits, `-` and `_`. A secret is named as an environment variable is. A header, a host, a repository and a package are each written as HTTP, DNS, GitHub and the registry write them. The message says which rule was broken.",
    },
    ENDPOINT = "KEPLER-C004" {
        status: 422,
        title: "A method, a path template or an endpoint is malformed",
        docs: "An endpoint is a method in capitals, one space and a path template starting with `/`, such as `GET /payments/{id}`. A probe gives a value for each parameter of its template in `params`, and for no other.",
    },
    URL = "KEPLER-C005" {
        status: 422,
        title: "A URL is not one Kepler can reach",
        docs: "A URL is absolute, http or https, names a host and holds no user or password: a credential is named in `auth`, never written into a URL. A surface's base is https unless the surface is `internal`, and has no query, no fragment and no trailing `/`.",
    },
    GLOB = "KEPLER-C006" {
        status: 422,
        title: "A glob is malformed",
        docs: "A glob is a relative path with `*`, `**`, `?` and `[...]` in it. An import's glob is relative to the directory kepler.toml is in; a consumer's path is relative to its repository and does not leave it.",
    },
    VALUE = "KEPLER-C007" {
        status: 422,
        title: "A setting has a value Kepler cannot use",
        docs: "A schedule is a cron expression of five fields, an interval is a whole number and a unit (`s`, `m`, `h`, `d` or `w`, as in `1d`), and a path is relative. The message says which setting and why.",
    },
    DUPLICATE = "KEPLER-C008" {
        status: 422,
        title: "Something is declared twice",
        docs: "Vendor ids are unique, and so are a vendor's surfaces, endpoints, probes and signal sources, and the consumers and imports. Remove one of the two, or tell them apart.",
    },
    UNKNOWN = "KEPLER-C009" {
        status: 422,
        title: "A reference names nothing that is declared",
        docs: "A probe names a surface and an endpoint of its own vendor, a consumer's `uses` and an import's `vendor_by_host` name declared vendors. Declare what is named, or correct the name.",
    },
    WRITES = "KEPLER-C010" {
        status: 422,
        title: "A probe could write to a vendor",
        docs: "Probes are read-only (GET, HEAD or OPTIONS) unless they are marked `mutating = true` and aimed at a surface whose environment is `sandbox`. A live API is never written to.",
    },
    SECRET = "KEPLER-C011" {
        status: 500,
        title: "A secret kepler.toml names cannot be read",
        docs: "A surface's `auth` names a secret, which is read from the environment variable of that name, from the file `<NAME>_FILE` names, or from the secrets directory. Set it one of those ways and only one; its value is never printed.",
    },
    UNREACHABLE = "KEPLER-C012" {
        status: 502,
        title: "A surface does not answer",
        docs: "The doctor sent one GET, with no credential, to the surface's base, and nothing answered, or the egress policy refused to send it. Any status counts as an answer. A surface on your own network needs `internal = true`.",
    },
    UNMATCHED = "KEPLER-C013" {
        status: 422,
        title: "A glob matches nothing",
        docs: "An import's glob found no cassette from the directory kepler.toml is in, or a consumer's path is in no file or directory of its checkout. Correct the glob, or record the cassettes first.",
    },
}

#[cfg(test)]
mod tests {
    use lunarlight_problem::index::Index;

    use super::CODES;

    const JSON: &str = include_str!("../../../errors.json");
    const PAGE: &str = include_str!("../../../ERRORS.md");

    #[test]
    fn the_published_index_is_the_codes_declared_here() {
        let published = Index::read(JSON).unwrap();
        let index = Index::of(CODES)
            .after(&published)
            .expect("no published code is removed or given to another problem");
        assert_eq!(
            index.to_string(),
            JSON,
            "errors.json is stale: run `just errors`"
        );
        assert_eq!(index.page(), PAGE, "ERRORS.md is stale: run `just errors`");
    }
}
