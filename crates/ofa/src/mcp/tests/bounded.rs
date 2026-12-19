use super::*;
use crate::mcp::session::{CUT_NOTE, bounded};

fn encoded(value: &Value) -> usize {
    serde_json::to_vec(value).unwrap().len()
}

#[test]
fn a_result_that_fits_keeps_its_data() {
    let data = Map::from_iter([("word".into(), json!("hi"))]);
    let value = bounded(ToolResult::structured("hi", data)).unwrap();
    assert_eq!(value["structuredContent"], json!({ "word": "hi" }));
}

#[test]
fn an_oversized_result_drops_its_data_before_its_text() {
    let text = "y".repeat(MAX_MESSAGE / 2);
    let data = Map::from_iter([("text".into(), json!(text))]);
    let value = bounded(ToolResult::structured(text.clone(), data)).unwrap();
    assert_eq!(value.get("structuredContent"), None);
    assert_eq!(value["content"][0]["text"], json!(text));
}

#[test]
fn text_that_escapes_or_spans_bytes_is_cut_within_the_bound_on_a_character() {
    for unit in ["\u{1}", "é", "😀"] {
        let value = bounded(ToolResult::text(unit.repeat(MAX_MESSAGE))).unwrap();
        assert!(encoded(&value) <= MAX_MESSAGE - 1024, "{unit:?}");
        let text = value["content"][0]["text"].as_str().unwrap();
        assert!(text.ends_with(CUT_NOTE));
        assert!(text.len() > MAX_MESSAGE / 8, "{unit:?} kept too little");
    }
}
