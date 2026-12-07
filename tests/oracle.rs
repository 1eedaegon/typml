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

/// An equation is in exactly one list, once. A list that lost its
/// contents would make its test pass without checking anything.
#[test]
fn the_lists_are_filled_and_do_not_overlap() {
    let lists = [
        ("cases", CASES),
        ("rejected", REJECTED),
        ("unsupported", UNSUPPORTED),
        ("gaps", GAPS),
    ];
    let mut seen = std::collections::HashMap::new();
    for (name, list) in lists {
        // Gaps are what is left to implement, which can be nothing.
        assert!(
            name == "gaps" || list.lines().count() > 0,
            "{name} is empty"
        );
        for case in list.lines() {
            if let Some(other) = seen.insert(case, name) {
                panic!("{case} is in {other} and in {name}");
            }
        }
    }
    assert_eq!(
        CASES.lines().count(),
        EXPECTED.lines().count(),
        "run scripts/oracle.sh"
    );
}

/// Every expected output is a whole `math` element, so a truncated file
/// cannot pass for a match.
#[test]
fn expected_output_is_well_formed() {
    for (case, expected) in CASES.lines().zip(EXPECTED.lines()) {
        assert!(
            expected.starts_with("<math") && expected.ends_with("</math>"),
            "{case}"
        );
        let (_, block) = (case, case.starts_with("$ ") && case.ends_with(" $"));
        assert_eq!(
            expected.starts_with("<math display=\"block\""),
            block,
            "{case}"
        );
    }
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
