//! Compares the output with what the Typst compiler writes for the same
//! equations. `scripts/oracle.sh` regenerates the expected output.

use typml::MathDisplay;

const CASES: &str = include_str!("oracle/cases.txt");
const EXPECTED: &str = include_str!("oracle/expected.txt");
const REJECTED: &str = include_str!("oracle/rejected.txt");
const UNSUPPORTED: &str = include_str!("oracle/unsupported.txt");
const GAPS: &str = include_str!("oracle/gaps.txt");

/// Splits `$x$` or `$ x $` into the source and whether it is a block.
fn parse_case(case: &str) -> (&str, MathDisplay) {
    let inner = case
        .strip_prefix('$')
        .and_then(|rest| rest.strip_suffix('$'))
        .unwrap_or_else(|| panic!("case without dollar signs: {case}"));
    let block = inner.starts_with(' ') && inner.ends_with(' ');
    let display = if block {
        MathDisplay::Block
    } else {
        MathDisplay::Inline
    };
    (inner, display)
}

#[test]
fn stylesheet_matches_the_typst_compiler() {
    assert_eq!(typml::CSS, include_str!("oracle/style.css"));
}

/// Equations the Typst compiler rejects have to be rejected here as well.
#[test]
fn rejects_what_the_typst_compiler_rejects() {
    let accepted: Vec<&str> = REJECTED
        .lines()
        .filter(|case| {
            let (source, display) = parse_case(case);
            typml::to_mathml(source, display).is_ok()
        })
        .collect();
    assert!(
        accepted.is_empty(),
        "accepted but invalid in Typst:\n{}",
        accepted.join("\n")
    );
}

/// Where the Typst compiler writes HTML into an equation, such as bold text
/// or a highlighted value, the result here is an error and not other output.
#[test]
fn rejects_what_needs_html() {
    let accepted: Vec<&str> = UNSUPPORTED
        .lines()
        .filter(|case| {
            let (source, display) = parse_case(case);
            typml::to_mathml(source, display).is_ok()
        })
        .collect();
    assert!(
        accepted.is_empty(),
        "accepted but HTML in Typst:\n{}",
        accepted.join("\n")
    );
}

/// What is valid in Typst but not implemented here is an error as well.
#[test]
fn rejects_what_is_not_implemented() {
    let accepted: Vec<&str> = GAPS
        .lines()
        .filter(|case| {
            let (source, display) = parse_case(case);
            typml::to_mathml(source, display).is_ok()
        })
        .collect();
    assert!(accepted.is_empty(), "accepted:\n{}", accepted.join("\n"));
}

#[test]
fn output_matches_the_typst_compiler() {
    let cases: Vec<&str> = CASES.lines().collect();
    let expected: Vec<&str> = EXPECTED.lines().collect();
    assert_eq!(cases.len(), expected.len(), "run scripts/oracle.sh");

    let mut failures = Vec::new();
    for (case, expected) in cases.iter().zip(&expected) {
        let (source, display) = parse_case(case);
        let actual = match typml::to_mathml(source, display) {
            Ok(mathml) => mathml,
            Err(error) => format!("error: {error}"),
        };
        if actual != *expected {
            failures.push(format!(
                "{case}\n  expected {expected}\n  actual   {actual}"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
}
