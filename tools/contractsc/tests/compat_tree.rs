//! `cargo contracts compat-tree` — every generated schema of two checkouts, classified at once.

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a failed assertion in a test binary is the reporting mechanism, not a hazard"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ratatoskr_contractsc::compat_tree::{
    ACCEPTED_BREAKS_PATH, AcceptedBreaks, read_schemas, schema_digest,
};

const SNAPSHOT: &str = "schemas/json-schema/platform/operation-snapshot.v1.schema.json";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("tools/contractsc sits two levels below the repository root")
        .to_path_buf()
}

/// A checkout that holds one schema and, optionally, an acceptance file.
fn checkout(tag: &str, schema: Option<&str>, accepted: Option<&str>) -> PathBuf {
    let root = std::env::temp_dir().join(format!("compat-tree-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    std::fs::create_dir_all(root.join(SNAPSHOT).parent().unwrap()).unwrap();
    std::fs::create_dir_all(root.join(ACCEPTED_BREAKS_PATH).parent().unwrap()).unwrap();
    if let Some(schema) = schema {
        std::fs::write(root.join(SNAPSHOT), schema).unwrap();
    }
    if let Some(accepted) = accepted {
        std::fs::write(root.join(ACCEPTED_BREAKS_PATH), accepted).unwrap();
    }
    root
}

fn committed() -> String {
    std::fs::read_to_string(repo_root().join(SNAPSHOT)).unwrap()
}

/// The committed snapshot schema after its required `kind` became optional and vanished.
fn broken() -> String {
    let mut schema: serde_json::Value = serde_json::from_str(&committed()).unwrap();
    schema["properties"].as_object_mut().unwrap().remove("kind");
    schema["required"]
        .as_array_mut()
        .unwrap()
        .retain(|name| name != "kind");
    serde_json::to_string_pretty(&schema).unwrap()
}

/// Runs the real command. Returns whether it succeeded, and what it printed.
fn run(base: &Path, head: &Path) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_contractsc"))
        .arg("--root")
        .arg(head)
        .arg("compat-tree")
        .arg(base)
        .output()
        .expect("contractsc runs");
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    (output.status.success(), printed)
}

fn acceptance(digest: &str) -> String {
    format!(
        "[[accepted]]\nschema = \"{SNAPSHOT}\"\nsha256 = \"{digest}\"\n\
         reason = \"No service reads the member yet, so nothing deployed can break.\"\n"
    )
}

#[test]
fn an_unchanged_tree_and_a_new_schema_pass() {
    let base = checkout("same-base", Some(&committed()), None);
    let head = checkout("same-head", Some(&committed()), None);
    let empty = checkout("same-empty", None, None);
    assert!(run(&base, &head).0);
    assert!(run(&empty, &head).0, "a schema that is new breaks nobody");
}

#[test]
fn a_baseline_without_schemas_is_an_error_and_not_a_pass() {
    let head = checkout("nobase-head", Some(&committed()), None);
    let (passed, printed) = run(&head.join("absent"), &head);
    assert!(!passed && printed.contains("no schemas/"), "{printed}");
}

#[test]
fn a_breaking_change_fails_and_names_the_schema_and_the_rule() {
    let base = checkout("break-base", Some(&committed()), None);
    let head = checkout("break-head", Some(&broken()), None);
    let (passed, printed) = run(&base, &head);
    assert!(!passed, "{printed}");
    assert!(
        printed.contains(SNAPSHOT) && printed.contains("property.removed"),
        "{printed}"
    );
}

#[test]
fn an_acceptance_covers_only_the_exact_schema_it_names() {
    let base = checkout("accept-base", Some(&committed()), None);
    let accepted = acceptance(&schema_digest(&broken()));
    let head = checkout("accept-head", Some(&broken()), Some(&accepted));
    let (passed, printed) = run(&base, &head);
    assert!(passed, "{printed}");
    assert!(
        printed.contains("property.removed"),
        "an accepted break is still printed: {printed}"
    );

    // The schema moved again after the review, so the acceptance no longer describes it.
    let moved = broken().replace("\"stage\"", "\"phase\"");
    let head = checkout("accept-moved", Some(&moved), Some(&accepted));
    let (passed, printed) = run(&base, &head);
    assert!(!passed && printed.contains("stale"), "{printed}");
}

#[test]
fn a_removed_schema_is_breaking_until_its_removal_is_accepted() {
    let base = checkout("remove-base", Some(&committed()), None);
    let head = checkout("remove-head", None, None);
    let (passed, printed) = run(&base, &head);
    assert!(!passed && printed.contains("schema.removed"), "{printed}");

    let head = checkout("remove-accepted", None, Some(&acceptance("removed")));
    assert!(run(&base, &head).0);
}

#[test]
fn the_committed_acceptances_are_current() {
    let root = repo_root();
    let text = std::fs::read_to_string(root.join(ACCEPTED_BREAKS_PATH)).expect("it is committed");
    let accepted = AcceptedBreaks::parse(&text).expect("it parses");
    let schemas: BTreeMap<String, String> = read_schemas(&root).expect("the schemas are readable");
    assert_eq!(accepted.stale(&schemas), Vec::<String>::new());
}
