//! Regular expressions, with the `regex` feature. The expected output in
//! `tests/oracle/regex` is what the Typst compiler writes.

use typml::MathDisplay;

const CASES: &str = include_str!("oracle/regex/cases.txt");
const EXPECTED: &str = include_str!("oracle/regex/expected.txt");
const REJECTED: &str = include_str!("oracle/regex/rejected.txt");

fn source(case: &str) -> &str {
    case.strip_prefix('$')
        .and_then(|case| case.strip_suffix('$'))
        .unwrap()
}

#[cfg(feature = "regex")]
#[test]
fn regular_expressions_give_the_output_of_the_typst_compiler() {
    let expected: Vec<&str> = EXPECTED.lines().collect();
    assert_eq!(
        CASES.lines().count(),
        expected.len(),
        "run scripts/oracle.sh"
    );
    let mut failures = Vec::new();
    for (case, expected) in CASES.lines().zip(expected) {
        match typml::to_mathml(source(case), MathDisplay::Inline) {
            Ok(mathml) if mathml == expected => {}
            Ok(mathml) => failures.push(format!("{case}\n  typst: {expected}\n  typml: {mathml}")),
            Err(error) => failures.push(format!("{case}\n  error: {error}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[cfg(feature = "regex")]
#[test]
fn what_the_typst_compiler_rejects_is_an_error() {
    for case in REJECTED.lines() {
        assert!(
            typml::to_mathml(source(case), MathDisplay::Inline).is_err(),
            "{case}"
        );
    }
}

#[cfg(not(feature = "regex"))]
#[test]
fn without_the_feature_a_regular_expression_is_an_error_that_names_it() {
    assert_eq!(CASES.lines().count(), EXPECTED.lines().count());
    for case in CASES.lines() {
        let error = typml::to_mathml(source(case), MathDisplay::Inline)
            .unwrap_err()
            .to_string();
        assert!(error.contains("`regex` feature"), "{case}: {error}");
    }
    let _ = REJECTED;
}
