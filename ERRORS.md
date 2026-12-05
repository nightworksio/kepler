# Errors

Every error code there is or has been. A code is never given to another
problem, so it is the thing to search for.

## `KEPLER-C001`

**kepler.toml is not TOML** (HTTP 422)

The file breaks the TOML syntax at the line and column given, so nothing in it was read. Correct it there; the message says what the reader expected.

## `KEPLER-C002`

**A key or value of kepler.toml is not one Kepler knows** (HTTP 422)

A key is unknown or misspelt, a required key is missing, or a value has the wrong type. Every key Kepler reads is listed in SPEC 3.3; nothing else is accepted, so a typo is never silently ignored.

## `KEPLER-C003`

**An id or a name breaks its rule** (HTTP 422)

Vendor and surface ids are 1 to 64 lowercase ASCII letters, digits, `-` and `_`. A secret is named as an environment variable is. A header, a host, a repository and a package are each written as HTTP, DNS, GitHub and the registry write them. The message says which rule was broken.

## `KEPLER-C004`

**A method, a path template or an endpoint is malformed** (HTTP 422)

An endpoint is a method in capitals, one space and a path template starting with `/`, such as `GET /payments/{id}`. A probe gives a value for each parameter of its template in `params`, and for no other.

## `KEPLER-C005`

**A URL is not one Kepler can reach** (HTTP 422)

A URL is absolute, http or https, names a host and holds no user or password: a credential is named in `auth`, never written into a URL. A surface's base is https unless the surface is `internal`, and has no query, no fragment and no trailing `/`.

## `KEPLER-C006`

**A glob is malformed** (HTTP 422)

A glob is a relative path with `*`, `**`, `?` and `[...]` in it. An import's glob is relative to the directory kepler.toml is in; a consumer's path is relative to its repository and does not leave it.

## `KEPLER-C007`

**A setting has a value Kepler cannot use** (HTTP 422)

A schedule is a cron expression of five fields, an interval is a whole number and a unit (`s`, `m`, `h`, `d` or `w`, as in `1d`), and a path is relative. The message says which setting and why.

## `KEPLER-C008`

**Something is declared twice** (HTTP 422)

Vendor ids are unique, and so are a vendor's surfaces, endpoints, probes and signal sources, and the consumers and imports. Remove one of the two, or tell them apart.

## `KEPLER-C009`

**A reference names nothing that is declared** (HTTP 422)

A probe names a surface and an endpoint of its own vendor, a consumer's `uses` and an import's `vendor_by_host` name declared vendors. Declare what is named, or correct the name.

## `KEPLER-C010`

**A probe could write to a vendor** (HTTP 422)

Probes are read-only (GET, HEAD or OPTIONS) unless they are marked `mutating = true` and aimed at a surface whose environment is `sandbox`. A live API is never written to.

## `KEPLER-C011`

**A secret kepler.toml names cannot be read** (HTTP 500)

A surface's `auth` names a secret, which is read from the environment variable of that name, from the file `<NAME>_FILE` names, or from the secrets directory. Set it one of those ways and only one; its value is never printed.

## `KEPLER-C012`

**A surface does not answer** (HTTP 502)

The doctor sent one GET, with no credential, to the surface's base, and nothing answered, or the egress policy refused to send it. Any status counts as an answer. A surface on your own network needs `internal = true`.

## `KEPLER-C013`

**A glob matches nothing** (HTTP 422)

An import's glob found no cassette from the directory kepler.toml is in, or a consumer's path is in no file or directory of its checkout. Correct the glob, or record the cassettes first.
