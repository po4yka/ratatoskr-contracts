//! The list, code, quote and table blocks of the Document IR (ADR-0011).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "assertions in a test binary"
)]

use ratatoskr_document_contracts::{Document, DocumentBlock};
use serde_json::json;

const FIXTURE: &str =
    include_str!("../../../fixtures/content/document/valid/structured-blocks.json");

/// The fixture document with `block` as its only block.
fn with_block(block: &serde_json::Value) -> Result<Document, String> {
    let mut document: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    let members = document.as_object_mut().unwrap();
    members.insert("blocks".to_owned(), json!([block]));
    serde_json::from_value(document).map_err(|error| error.to_string())
}

fn table(header: &serde_json::Value, rows: &serde_json::Value) -> Result<Document, String> {
    with_block(&json!({
        "kind": "table",
        "block_id": "018f0000-0000-7000-8000-000000000065",
        "header": header,
        "rows": rows,
    }))
}

#[test]
fn every_new_kind_round_trips_without_loss() {
    let document: Document = serde_json::from_str(FIXTURE).expect("the fixture decodes");
    let expected: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    assert_eq!(serde_json::to_value(&document).unwrap(), expected);
}

#[test]
fn code_keeps_its_whitespace() {
    let document: Document = serde_json::from_str(FIXTURE).expect("the fixture decodes");
    let texts: Vec<&str> = document
        .blocks
        .iter()
        .filter_map(|block| match block {
            DocumentBlock::Code { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        texts,
        [
            "fn main() {\n    println!(\"hi\");\n}\n",
            "\tplain  text\n\n"
        ]
    );
}

#[test]
fn a_table_is_rectangular_and_has_a_cell() {
    assert!(table(&json!(["a", "b"]), &json!([])).is_ok(), "header only");
    assert!(
        table(&json!([]), &json!([["a"], ["b"]])).is_ok(),
        "no header"
    );

    let ragged = table(&json!([]), &json!([["a", "b"], ["c"]])).unwrap_err();
    assert!(ragged.contains("row 1 has 1 cells, expected 2"), "{ragged}");
    for (header, rows) in [(json!([]), json!([])), (json!([]), json!([[], []]))] {
        let empty = table(&header, &rows).unwrap_err();
        assert!(empty.contains("has no cell"), "{empty}");
    }
}

#[test]
fn a_new_kind_takes_part_in_the_block_identifier_check() {
    let mut document: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    let blocks = document
        .get_mut("blocks")
        .and_then(serde_json::Value::as_array_mut)
        .unwrap();
    let quote = blocks
        .iter()
        .find(|block| block.get("kind") == Some(&json!("quote")))
        .cloned()
        .unwrap();
    blocks.push(quote);
    let error = serde_json::from_value::<Document>(document).unwrap_err();
    assert!(error.to_string().contains("duplicate block identifier"));
}
