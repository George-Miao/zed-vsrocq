use std::collections::BTreeSet;

use tree_sitter::{Parser, Query, QueryCursor, StreamingIterator};

#[test]
fn custom_notation_keeps_later_definition_and_proof_highlights() {
    let language = tree_sitter_rocq::LANGUAGE.into();
    let source = include_bytes!("fixtures/custom_notation.v");
    let mut parser = Parser::new();
    parser.set_language(&language).unwrap();
    let tree = parser.parse(source, None).unwrap();
    let query = Query::new(&language, include_str!("../languages/rocq/highlights.scm")).unwrap();
    let mut cursor = QueryCursor::new();
    let mut captures = cursor.captures(&query, tree.root_node(), source.as_slice());
    let mut highlighted = BTreeSet::new();
    while let Some((matched, index)) = captures.next() {
        let capture = matched.captures[*index];
        highlighted.insert((
            query.capture_names()[capture.index as usize],
            capture.node.utf8_text(source).unwrap(),
        ));
    }
    for expected in [
        ("function", "after_custom"),
        ("function", "after_proof"),
        ("keyword", "Proof"),
        ("keyword", "Qed"),
    ] {
        assert!(highlighted.contains(&expected), "missing highlight: {expected:?}");
    }
}
