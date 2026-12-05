//! The rule over the repository's files: never a docs site (AGENTS.md
//! rule 6).
//!
//! Kepler emits formats; rendering them is someone else's tool. [`findings`]
//! names every file that is part of a site rather than a format:
//!
//! - a page, a stylesheet or a page template (`.html`, `.css`, `.hbs`, …);
//! - the configuration of a site generator (`book.toml`, `mkdocs.yml`, …);
//! - a workflow that publishes to GitHub Pages.
//!
//! A file under a `tests/` or `fixtures/` directory is input to a test (a
//! vendor's changelog page, for the HTML watch of SPEC 3.6) and is not
//! judged. Neither is what git and cargo keep for themselves. `deny.toml`
//! holds the same rule over the dependency graph: no crate that builds a site
//! or renders pages.

use std::fmt;
use std::path::Path;

use crate::workspace::{ReadError, Workspace, entries, read};

/// The extensions of pages, stylesheets and page templates.
const PAGE_EXTENSIONS: &[&str] = &[
    "html",
    "htm",
    "xhtml",
    "css",
    "scss",
    "sass",
    "less",
    "hbs",
    "handlebars",
    "liquid",
    "njk",
    "mustache",
];

/// The files a site generator is configured by.
const SITE_CONFIGS: &[&str] = &[
    "book.toml",
    "mkdocs.yml",
    "mkdocs.yaml",
    "docusaurus.config.js",
    "docusaurus.config.ts",
    "_config.yml",
    "hugo.toml",
    "hugo.yaml",
    "antora.yml",
    "astro.config.mjs",
    ".vitepress",
];

/// What a workflow that publishes to GitHub Pages says.
const PAGES_ACTIONS: &[&str] = &[
    "actions/deploy-pages",
    "actions/upload-pages-artifact",
    "actions/configure-pages",
    "peaceiris/actions-gh-pages",
    "JamesIves/github-pages-deploy-action",
];

/// Directories that are not the repository's own files.
const SKIPPED: &[&str] = &[".git", ".claude", "target", "node_modules"];

/// Directories whose files are input to a test.
const TEST_INPUTS: &[&str] = &["tests", "fixtures"];

/// One file that is part of a docs site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The file, as written from the workspace's root.
    pub file: String,
    /// What it is.
    pub what: &'static str,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} is {}; Kepler emits formats, never a docs site (AGENTS.md rule 6)",
            self.file, self.what
        )
    }
}

/// What `name`, a file's name, makes it, when it is part of a site.
#[must_use]
pub fn site_file(name: &str) -> Option<&'static str> {
    if SITE_CONFIGS.contains(&name) {
        return Some("the configuration of a site generator");
    }
    let extension = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
    PAGE_EXTENSIONS
        .contains(&extension.as_str())
        .then_some("a page, a stylesheet or a page template")
}

/// Whether a workflow's text publishes to GitHub Pages.
#[must_use]
pub fn publishes_pages(workflow: &str) -> bool {
    workflow
        .lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with('#'))
        .any(|line| PAGES_ACTIONS.iter().any(|action| line.contains(action)))
}

/// Every file of the repository at `workspace`'s root that is part of a
/// docs site.
///
/// # Errors
///
/// When a directory or a workflow cannot be read.
pub fn findings(workspace: &Workspace) -> Result<Vec<Finding>, ReadError> {
    let mut found = Vec::new();
    walk(workspace, &workspace.root, &mut found)?;
    Ok(found)
}

fn walk(
    workspace: &Workspace,
    directory: &Path,
    found: &mut Vec<Finding>,
) -> Result<(), ReadError> {
    for path in entries(directory)? {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        if let Some(what) = site_file(&name) {
            found.push(Finding {
                file: workspace.label(&path),
                what,
            });
            continue;
        }
        if path.is_dir() {
            if !SKIPPED.contains(&name.as_str()) && !TEST_INPUTS.contains(&name.as_str()) {
                walk(workspace, &path, found)?;
            }
        } else if in_workflows(workspace, &path) && publishes_pages(&read(&path)?) {
            found.push(Finding {
                file: workspace.label(&path),
                what: "a workflow that publishes to GitHub Pages",
            });
        }
    }
    Ok(())
}

fn in_workflows(workspace: &Workspace, path: &Path) -> bool {
    path.parent() == Some(workspace.root.join(".github/workflows").as_path())
}

#[cfg(test)]
mod tests {
    use super::{publishes_pages, site_file};

    #[test]
    fn pages_stylesheets_and_templates_are_site_files() {
        for name in [
            "index.html",
            "INDEX.HTM",
            "theme.css",
            "page.hbs",
            "base.liquid",
        ] {
            assert!(site_file(name).is_some(), "{name}");
        }
    }

    #[test]
    fn a_site_generator_configuration_is_a_site_file() {
        for name in [
            "book.toml",
            "mkdocs.yml",
            "docusaurus.config.ts",
            ".vitepress",
        ] {
            assert_eq!(
                site_file(name),
                Some("the configuration of a site generator"),
                "{name}"
            );
        }
    }

    #[test]
    fn formats_and_sources_are_not() {
        for name in [
            "openapi.json",
            "shape.schema.json",
            "api.tsp",
            "README.md",
            "lib.rs",
            "Cargo.toml",
            "html",
        ] {
            assert_eq!(site_file(name), None, "{name}");
        }
    }

    #[test]
    fn a_workflow_that_deploys_pages_publishes_them() {
        assert!(publishes_pages(
            "jobs:\n  site:\n    steps:\n      - uses: actions/deploy-pages@abc # v4\n"
        ));
        assert!(!publishes_pages(
            "jobs:\n  ci:\n    steps:\n      # not actions/deploy-pages\n      - run: cargo test\n"
        ));
    }
}
