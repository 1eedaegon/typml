//! A preamble behaves like the same markup in a block around the equation.
//! The block forms are in the oracle corpus, so they are checked against
//! the Typst compiler.

use typml::{Config, Converter, MathDisplay};

const CASES: &str = include_str!("oracle/cases.txt");

fn converter(preamble: &str) -> Converter {
    Converter::new(Config {
        preamble: preamble.into(),
        ..Config::default()
    })
    .unwrap()
}

#[test]
fn a_preamble_equals_a_block_around_the_equation() {
    let pairs = [
        (r#"#set math.mat(delim: "[");"#, "mat(1, 2; 3, 4)"),
        ("#let ket(x) = $lr(| #x chevron.r)$;", "ket(psi) + ket(phi)"),
        (
            r#"#set math.frac(style: "horizontal"); #let half = $1/2$;"#,
            "half + (a + b)/c",
        ),
        (
            r#"#let vv(x) = $bold(#x)$; #set math.vec(delim: "[");"#,
            "vv(a) dot vec(1, 2)",
        ),
    ];
    for (preamble, equation) in pairs {
        let block = format!("#[{preamble} ${equation}$]");
        assert!(
            CASES.lines().any(|case| case == format!("${block}$")),
            "add to tests/oracle/cases.txt: ${block}$"
        );
        let expected = typml::to_mathml(&block, MathDisplay::Inline).unwrap();
        let actual = converter(preamble)
            .to_mathml(equation, MathDisplay::Inline)
            .unwrap();
        assert_eq!(actual, expected, "{preamble}");
    }
}

#[test]
fn what_a_preamble_shows_is_dropped() {
    let mathml = converter("Some text. #let two = 2").to_mathml("two", MathDisplay::Inline);
    assert_eq!(mathml.unwrap(), "<math><mn>2</mn></math>");
}

#[test]
fn an_empty_preamble_changes_nothing() {
    let plain = typml::to_mathml("mat(1, 2)", MathDisplay::Block).unwrap();
    assert_eq!(
        converter("  ")
            .to_mathml("mat(1, 2)", MathDisplay::Block)
            .unwrap(),
        plain
    );
    assert_eq!(
        Converter::default()
            .to_mathml("mat(1, 2)", MathDisplay::Block)
            .unwrap(),
        plain
    );
}

#[test]
fn equations_do_not_see_each_other() {
    let converter = converter("#let one = 1");
    assert!(
        converter
            .to_mathml("#let two = 2; one + two", MathDisplay::Inline)
            .is_ok()
    );
    let error = converter.to_mathml("two", MathDisplay::Inline).unwrap_err();
    assert_eq!(error.to_string(), "unknown variable: two");
}

#[test]
fn a_wrong_preamble_is_an_error_when_the_converter_is_made() {
    let error = |preamble: &str| {
        Converter::new(Config {
            preamble: preamble.into(),
            ..Config::default()
        })
        .unwrap_err()
        .to_string()
    };
    assert_eq!(
        error("#let x = nope"),
        "in the preamble: unknown variable: nope"
    );
    assert!(error("#let = 1").starts_with("in the preamble: "));
    assert!(error("#while true {}").contains("too long"));
}
