//! The compatibility classifier over a whole checkout: every generated JSON Schema of a base
//! revision against the same path in this one.
//!
//! A blocking difference fails unless `compat/accepted-breaks.toml` accepts it. An entry names the
//! SHA-256 of the exact new schema, so it cannot cover a later change of the same contract. When
//! the schema moves again the entry is stale, and a stale entry fails until it is deleted.

use std::collections::BTreeMap;
use std::path::Path;

use sha2::Digest as _;

use crate::compat::{self, ReportFormat};
use crate::{SCHEMA_SUFFIX, SCHEMAS_DIR};

/// The repository-relative path of the accepted breaking changes.
pub const ACCEPTED_BREAKS_PATH: &str = "compat/accepted-breaks.toml";

/// The `sha256` value that accepts the removal of a schema.
const REMOVED: &str = "removed";

/// The parsed `compat/accepted-breaks.toml`.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptedBreaks {
    /// One entry for each schema whose blocking change a reviewer accepted.
    #[serde(default)]
    pub accepted: Vec<AcceptedBreak>,
}

/// One accepted breaking change.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptedBreak {
    /// Repository-relative path of the schema.
    pub schema: String,
    /// Lowercase hex SHA-256 of the new schema file, or `removed`.
    pub sha256: String,
    /// Why no consumer breaks, for the reader of the diff.
    pub reason: String,
}

impl AcceptedBreaks {
    /// Parses the acceptance file.
    ///
    /// # Errors
    ///
    /// The TOML error, or the schema of an entry without a reason.
    pub fn parse(text: &str) -> Result<Self, String> {
        let parsed: Self = toml::from_str(text).map_err(|error| error.to_string())?;
        for entry in &parsed.accepted {
            if entry.reason.trim().is_empty() {
                return Err(format!("{}: the reason is empty", entry.schema));
            }
        }
        Ok(parsed)
    }

    /// The schemas of the entries that no longer describe the tree.
    #[must_use]
    pub fn stale(&self, schemas: &BTreeMap<String, String>) -> Vec<String> {
        self.accepted
            .iter()
            .filter(|entry| entry.sha256 != current(schemas, &entry.schema))
            .map(|entry| entry.schema.clone())
            .collect()
    }

    /// Whether an entry accepts what `schema` is in this tree.
    fn covers(&self, schemas: &BTreeMap<String, String>, schema: &str) -> bool {
        let digest = current(schemas, schema);
        self.accepted
            .iter()
            .any(|entry| entry.schema == schema && entry.sha256 == digest)
    }
}

/// What an acceptance entry for `schema` must name.
fn current(schemas: &BTreeMap<String, String>, schema: &str) -> String {
    schemas
        .get(schema)
        .map_or_else(|| REMOVED.to_owned(), |body| schema_digest(body))
}

/// The digest an acceptance entry names.
#[must_use]
pub fn schema_digest(body: &str) -> String {
    hex::encode(sha2::Sha256::digest(body.as_bytes()))
}

/// Every generated JSON Schema under `root`, keyed by its repository-relative path.
///
/// # Errors
///
/// The I/O error, with the path it concerns.
pub fn read_schemas(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut schemas = BTreeMap::new();
    for path in crate::fixtures::walk_all(&root.join(SCHEMAS_DIR)) {
        let relative = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if relative.ends_with(SCHEMA_SUFFIX) {
            let body = std::fs::read_to_string(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            schemas.insert(relative, body);
        }
    }
    Ok(schemas)
}

/// The classified difference between two trees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeReport {
    /// What to print.
    pub text: String,
    /// How many problems block the change.
    pub blocking: usize,
}

/// Classifies every schema of `base` against `head`.
///
/// # Errors
///
/// The path of a schema that is not JSON.
pub fn classify(
    base: &BTreeMap<String, String>,
    head: &BTreeMap<String, String>,
    accepted: &AcceptedBreaks,
) -> Result<TreeReport, String> {
    let mut parts: Vec<String> = Vec::new();
    let mut blocking = 0;
    for (schema, old) in base {
        let (report, blocks) = match head.get(schema) {
            Some(new) if new == old => continue,
            Some(new) => {
                let findings = compat::classify(&json(schema, old)?, &json(schema, new)?);
                let report = compat::report(&findings, ReportFormat::Text)
                    .map_err(|error| error.to_string())?;
                (report, compat::is_blocking(&findings))
            }
            None => (
                "breaking       schema.removed\n               the schema is gone\n".to_owned(),
                true,
            ),
        };
        let verdict = match (blocks, accepted.covers(head, schema)) {
            (false, _) => "compatible",
            (true, true) => "accepted break",
            (true, false) => {
                blocking += 1;
                "BLOCKING"
            }
        };
        parts.push(format!("{verdict}: {schema}\n{report}"));
        if verdict == "BLOCKING" {
            parts.push(format!(
                "to accept it, add the schema to {ACCEPTED_BREAKS_PATH} with sha256 = \"{}\"\n",
                current(head, schema)
            ));
        }
    }
    for schema in accepted.stale(head) {
        blocking += 1;
        parts.push(format!(
            "stale: {ACCEPTED_BREAKS_PATH} accepts another form of {schema}; delete the entry\n"
        ));
    }
    parts.push(format!(
        "compat: {} schemas compared, {blocking} blocking\n",
        base.len()
    ));
    Ok(TreeReport {
        text: parts.concat(),
        blocking,
    })
}

/// Parses one schema body.
fn json(schema: &str, body: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(body).map_err(|error| format!("{schema} is not JSON: {error}"))
}
