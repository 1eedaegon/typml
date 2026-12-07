//! What needs a feature of typml: `regex` and `lorem`. The expected output in
//! `tests/oracle/{feature}` is what the Typst compiler writes. Without the
//! feature, each of those equations is an error that names it.

use typml::MathDisplay;

struct Corpus {
    feature: &'static str,
    enabled: bool,
    cases: &'static str,
    expected: &'static str,
    rejected: &'static str,
}

const CORPORA: [Corpus; 2] = [
    Corpus {
        feature: "regex",
        enabled: cfg!(feature = "regex"),
        cases: include_str!("oracle/regex/cases.txt"),
        expected: include_str!("oracle/regex/expected.txt"),
        rejected: include_str!("oracle/regex/rejected.txt"),
    },
    Corpus {
        feature: "lorem",
        enabled: cfg!(feature = "lorem"),
        cases: include_str!("oracle/lorem/cases.txt"),
        expected: include_str!("oracle/lorem/expected.txt"),
        rejected: include_str!("oracle/lorem/rejected.txt"),
    },
];

/// The source of a case and whether it is a block equation, from `$ x $`
/// or `$x$`.
fn equation(case: &str) -> (&str, MathDisplay) {
    let inner = case
        .strip_prefix('$')
        .and_then(|case| case.strip_suffix('$'))
        .unwrap();
    if inner.len() > 1 && inner.starts_with(' ') && inner.ends_with(' ') {
        (inner, MathDisplay::Block)
    } else {
        (inner, MathDisplay::Inline)
    }
}

#[test]
fn with_its_feature_each_equation_gives_the_output_of_the_typst_compiler() {
    let mut failures = Vec::new();
    for corpus in CORPORA.iter().filter(|corpus| corpus.enabled) {
        let expected: Vec<&str> = corpus.expected.lines().collect();
        assert_eq!(
            corpus.cases.lines().count(),
            expected.len(),
            "run scripts/oracle.sh"
        );
        for (case, expected) in corpus.cases.lines().zip(expected) {
            let (source, display) = equation(case);
            match typml::to_mathml(source, display) {
                Ok(mathml) if mathml == expected => {}
                Ok(mathml) => {
                    failures.push(format!("{case}\n  typst: {expected}\n  typml: {mathml}"))
                }
                Err(error) => failures.push(format!("{case}\n  error: {error}")),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn with_its_feature_what_the_typst_compiler_rejects_is_an_error() {
    for corpus in CORPORA.iter().filter(|corpus| corpus.enabled) {
        for case in corpus.rejected.lines() {
            let (source, display) = equation(case);
            assert!(typml::to_mathml(source, display).is_err(), "{case}");
        }
    }
}

#[test]
fn without_its_feature_each_equation_is_an_error_that_names_it() {
    for corpus in CORPORA.iter().filter(|corpus| !corpus.enabled) {
        assert_eq!(
            corpus.cases.lines().count(),
            corpus.expected.lines().count()
        );
        for case in corpus.cases.lines() {
            let (source, display) = equation(case);
            let error = typml::to_mathml(source, display).unwrap_err().to_string();
            let name = format!("`{}` feature", corpus.feature);
            assert!(error.contains(&name), "{case}: {error}");
        }
    }
}
