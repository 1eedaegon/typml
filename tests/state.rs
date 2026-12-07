//! `state` and `context` across the equations of one document. The expected
//! output in `tests/oracle/state` is what the Typst compiler writes for the
//! preamble followed by every equation, in order.

use typml::{Config, Converter, Document, MathDisplay};

const PREAMBLE: &str = include_str!("oracle/state/preamble.typ");
const CASES: &str = include_str!("oracle/state/cases.txt");
const EXPECTED: &str = include_str!("oracle/state/expected.txt");

fn converter(preamble: &str) -> Converter {
    Converter::new(Config {
        preamble: preamble.into(),
        ..Config::default()
    })
    .unwrap()
}

fn inline(
    converter: &Converter,
    document: &mut Document,
    source: &str,
) -> Result<String, typml::Error> {
    converter
        .convert_in(source, MathDisplay::Inline, document)
        .map(|output| output.mathml)
}

#[test]
fn a_document_gives_the_output_of_the_typst_compiler() {
    let converter = converter(PREAMBLE);
    let mut document = Document::default();
    let cases: Vec<&str> = CASES.lines().collect();
    let expected: Vec<&str> = EXPECTED.lines().collect();
    assert_eq!(cases.len(), expected.len());

    let mut failures = Vec::new();
    for (case, expected) in cases.iter().zip(expected) {
        let source = case
            .strip_prefix('$')
            .and_then(|c| c.strip_suffix('$'))
            .unwrap();
        match inline(&converter, &mut document, source) {
            Ok(mathml) if mathml == expected => {}
            Ok(mathml) => failures.push(format!("{case}\n  typst: {expected}\n  typml: {mathml}")),
            Err(error) => failures.push(format!("{case}\n  error: {error}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn without_a_document_every_equation_starts_from_the_preamble() {
    let converter = converter("#let s = state(\"x\", 1)\n#s.update(v => v + 1)");
    for _ in 0..2 {
        assert_eq!(
            converter
                .to_mathml("#context s.get()", MathDisplay::Inline)
                .unwrap(),
            "<math><mn>2</mn></math>"
        );
    }
}

#[test]
fn get_needs_a_context_even_in_a_show_rule() {
    let message = typml::to_mathml("#state(\"x\").get()", MathDisplay::Inline)
        .unwrap_err()
        .to_string();
    assert_eq!(message, "can only be used when context is known");
    let message = Converter::new(Config {
        preamble: "#show math.frac: it => state(\"x\").get()".into(),
        ..Config::default()
    })
    .and_then(|converter| converter.to_mathml("a/b", MathDisplay::Inline))
    .unwrap_err()
    .to_string();
    assert_eq!(message, "can only be used when context is known");
}

#[test]
fn what_needs_the_rest_of_the_document_is_unsupported() {
    let message = typml::to_mathml("#context state(\"x\").final()", MathDisplay::Inline)
        .unwrap_err()
        .to_string();
    assert!(
        message.starts_with("not supported: state.final"),
        "{message}"
    );
}

#[test]
fn a_state_the_next_equation_cannot_get_is_an_error_there_not_a_guess() {
    let converter = converter("");
    let mut document = Document::default();
    // A function cannot go to the next equation.
    let message = inline(&converter, &mut document, "#state(\"f\").update((x => x,))")
        .unwrap_err()
        .to_string();
    assert!(message.contains("holds a function"), "{message}");

    // Updated only by functions from one init, then read with another.
    inline(
        &converter,
        &mut document,
        "#state(\"k\", 1).update(v => v + 1)",
    )
    .unwrap();
    assert_eq!(
        inline(&converter, &mut document, "#context state(\"k\", 1).get()").unwrap(),
        "<math><mn>2</mn></math>"
    );
    let message = inline(&converter, &mut document, "#context state(\"k\", 5).get()")
        .unwrap_err()
        .to_string();
    assert!(message.contains("init differs"), "{message}");

    // Once set, the value no longer depends on the init.
    inline(&converter, &mut document, "#state(\"k\").update(7)").unwrap();
    assert_eq!(
        inline(&converter, &mut document, "#context state(\"k\", 5).get()").unwrap(),
        "<math><mn>7</mn></math>"
    );
}

#[test]
fn a_failed_equation_leaves_the_document_as_it_was() {
    let converter = converter("");
    let mut document = Document::default();
    inline(&converter, &mut document, "#state(\"n\").update(1)").unwrap();
    assert!(
        inline(
            &converter,
            &mut document,
            "#state(\"n\").update(2) #panic()"
        )
        .is_err()
    );
    assert_eq!(
        inline(&converter, &mut document, "#context state(\"n\").get()").unwrap(),
        "<math><mn>1</mn></math>"
    );
}

#[test]
fn a_document_can_go_to_another_thread() {
    fn send<T: Send>(_: &T) {}
    send(&Document::default());
}
