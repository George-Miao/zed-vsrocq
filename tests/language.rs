use std::collections::BTreeSet;

use tree_sitter::{Parser, Query, QueryCursor, StreamingIterator};

#[test]
fn rocq_queries_load_and_highlight_proof_endings() {
    let language = tree_sitter_rocq::LANGUAGE.into();
    let mut parser = Parser::new();
    parser.set_language(&language).unwrap();
    let source = b"Lemma checked : True.\nProof. exact I. Qed.\nLemma admitted : True.\nAdmitted.\nDefinition transparent : True.\nProof. exact I. Defined.\nGoal True.\nAbort.\n";
    let tree = parser.parse(source, None).unwrap();
    assert!(!tree.root_node().has_error());
    let mut keywords = BTreeSet::new();
    for (name, text) in [
        ("highlights", include_str!("../languages/rocq/highlights.scm")),
        ("outline", include_str!("../languages/rocq/outline.scm")),
        ("brackets", include_str!("../languages/rocq/brackets.scm")),
        ("indents", include_str!("../languages/rocq/indents.scm")),
    ] {
        let query = Query::new(&language, text).unwrap_or_else(|error| panic!("Rocq {name} query must load: {error}"));
        if name == "highlights" {
            let mut cursor = QueryCursor::new();
            let mut captures = cursor.captures(&query, tree.root_node(), source.as_slice());
            while let Some((matched, index)) = captures.next() {
                let capture = matched.captures[*index];
                if query.capture_names()[capture.index as usize] == "keyword" {
                    keywords.insert(capture.node.utf8_text(source).unwrap());
                }
            }
        }
    }
    for ending in ["Qed", "Admitted", "Defined", "Abort"] {
        assert!(keywords.contains(ending), "{ending} must have keyword highlighting");
    }
}

fn assert_outline(source: &str, expected: &[(&str, &[&str], &str)]) {
    let language = tree_sitter_rocq::LANGUAGE.into();
    let mut parser = Parser::new();
    parser.set_language(&language).unwrap();
    let tree = parser.parse(source, None).unwrap();
    assert!(!tree.root_node().has_error(), "{}", tree.root_node().to_sexp());
    let query = Query::new(&language, include_str!("../languages/rocq/outline.scm")).unwrap();
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());
    let mut offset = 0;
    for &(command, context, name) in expected {
        let start = offset + source[offset..].find(command).unwrap();
        offset = start + command.len();
        let range = |text: &str| {
            let pos = start + command.find(text).unwrap();
            pos..pos + text.len()
        };
        let matched = matches
            .next()
            .unwrap_or_else(|| panic!("missing outline entry for {name}"));
        let mut captures = matched
            .captures
            .iter()
            .map(|capture| (query.capture_names()[capture.index as usize], capture.node.byte_range()));
        assert_eq!(captures.next(), Some(("item", start..offset)), "{command}");
        for &keyword in context {
            assert_eq!(captures.next(), Some(("context", range(keyword))), "{command}");
        }
        assert_eq!(captures.next(), Some(("name", range(name))), "{command}");
        assert_eq!(captures.next(), None, "{command}");
    }
    assert!(matches.next().is_none(), "unexpected outline entry");
}

#[test]
fn outline_lists_tactics_but_not_arguments_or_invocations() {
    let source = "Section Helpers.
Ltac via f x :=
  apply f; exact x. Ltac finish := exact I.
Lemma demo : (True -> True) -> True.
Proof. intro h. via h I. Qed.
End Helpers.";
    assert_outline(source, &[
        ("Section Helpers", &[], "Helpers"),
        ("Ltac via f x :=\n  apply f; exact x", &["Ltac"], "via"),
        ("Ltac finish := exact I", &["Ltac"], "finish"),
        ("Lemma demo : (True -> True) -> True", &[], "demo"),
    ]);
}

#[test]
fn outline_distinguishes_notation_declarations_from_formats_and_where_clauses() {
    let source = r#"Module Symbols.
Inductive flag := On | Off.
Reserved Notation "x '==' y" (at level 70).
Notation "x '==' y" := (eq x y)
  (format "x  '=='  y") : nat_scope.
Notation "x '==' y" := (eq x y) : type_scope.
Notation "x + y" := (plus x y) : nat_scope.
Fixpoint my_add n m := n + m
where "x +++ y" := (my_add x y)
and "x ++++ y" := (my_add y x).
End Symbols."#;
    let equality = r#""x '==' y""#;
    assert_outline(source, &[
        ("Module Symbols", &[], "Symbols"),
        ("Inductive flag := On | Off", &[], "flag"),
        (
            r#"Reserved Notation "x '==' y" (at level 70)"#,
            &["Reserved", "Notation"],
            equality,
        ),
        (
            r#"Notation "x '==' y" := (eq x y)
  (format "x  '=='  y") : nat_scope"#,
            &["Notation"],
            equality,
        ),
        (
            r#"Notation "x '==' y" := (eq x y) : type_scope"#,
            &["Notation"],
            equality,
        ),
        (
            r#"Notation "x + y" := (plus x y) : nat_scope"#,
            &["Notation"],
            r#""x + y""#,
        ),
        (
            r#"Fixpoint my_add n m := n + m
where "x +++ y" := (my_add x y)
and "x ++++ y" := (my_add y x)"#,
            &[],
            "my_add",
        ),
    ]);
}

#[test]
fn outline_skips_custom_quotation_contents_and_keeps_later_declarations() {
    let source = concat!(
        include_str!("fixtures/custom_notation.v"),
        "\nLtac after_quote := exact I."
    );
    let custom = source.split_inclusive("|]").next().unwrap();
    assert_outline(source, &[
        (custom, &[], "custom"),
        ("Definition after_custom : nat := 0", &[], "after_custom"),
        ("Example after_proof : True", &[], "after_proof"),
        ("Ltac after_quote := exact I", &["Ltac"], "after_quote"),
    ]);
}
