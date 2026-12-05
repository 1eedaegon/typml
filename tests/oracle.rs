//! Compares the output with what the Typst compiler writes for the same
//! equations. `scripts/oracle.sh` regenerates the expected output.

const CASES: &str = include_str!("oracle/cases.txt");
const EXPECTED: &str = include_str!("oracle/expected.txt");

/// Splits `$x$` or `$ x $` into the source and whether it is a block.
fn parse_case(case: &str) -> (&str, bool) {
    let inner = case
        .strip_prefix('$')
        .and_then(|rest| rest.strip_suffix('$'))
        .unwrap_or_else(|| panic!("case without dollar signs: {case}"));
    let block = inner.starts_with(' ') && inner.ends_with(' ');
    (inner, block)
}

#[test]
fn output_matches_the_typst_compiler() {
    let cases: Vec<&str> = CASES.lines().collect();
    let expected: Vec<&str> = EXPECTED.lines().collect();
    assert_eq!(cases.len(), expected.len(), "run scripts/oracle.sh");

    let mut failures = Vec::new();
    for (case, expected) in cases.iter().zip(&expected) {
        let (source, block) = parse_case(case);
        let actual = match typml::to_mathml(source, block) {
            Ok(mathml) => mathml,
            Err(error) => format!("error: {error}"),
        };
        if actual != *expected {
            failures.push(format!("{case}\n  expected {expected}\n  actual   {actual}"));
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
