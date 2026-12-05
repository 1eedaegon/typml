//! The extensions: what Typst's MathML leaves out or breaks, written in
//! typml's own way. No compiler output exists to compare with, so the
//! expected output here is what was checked in browsers.

use typml::{Config, Converter, MathDisplay};

fn extended(source: &str) -> String {
    converter()
        .to_mathml(source, MathDisplay::Inline)
        .unwrap_or_else(|error| panic!("{source}: {error}"))
}

fn converter() -> Converter {
    Converter::new(Config {
        extensions: true,
        ..Config::default()
    })
    .unwrap()
}

const CANCEL: &str = "padding: 0.15em 0.1em; margin: -0.15em -0.1em; background: ";
const RISING: &str = "linear-gradient(to bottom right, transparent calc(50% - 0.03em), \
    currentColor calc(50% - 0.03em), currentColor calc(50% + 0.03em), \
    transparent calc(50% + 0.03em))";
const FALLING: &str = "linear-gradient(to top right, transparent calc(50% - 0.03em), \
    currentColor calc(50% - 0.03em), currentColor calc(50% + 0.03em), \
    transparent calc(50% + 0.03em))";

#[test]
fn without_extensions_the_output_is_typsts() {
    let plain = Converter::new(Config::default()).unwrap();
    for source in ["overline(x)", "cancel(x)", "mat(1, 2; augment: #1)"] {
        assert_eq!(
            plain.to_mathml(source, MathDisplay::Inline).unwrap(),
            typml::to_mathml(source, MathDisplay::Inline).unwrap(),
        );
    }
    for source in ["#[*a*]", "#(1, 2)", "f#['s]"] {
        assert!(
            plain.to_mathml(source, MathDisplay::Inline).is_err(),
            "{source}"
        );
    }
}

#[test]
fn equations_without_these_elements_do_not_change() {
    for source in [
        "a^2 + b^2",
        "mat(1, 2; 3, 4)",
        "sum_(i=1)^n i",
        "hat(x) \"text\"",
    ] {
        assert_eq!(
            extended(source),
            typml::to_mathml(source, MathDisplay::Inline).unwrap()
        );
    }
}

#[test]
fn a_line_over_or_under_is_a_border() {
    assert_eq!(
        extended("overline(x + y)"),
        "<math><mrow style=\"border-top: 0.05em solid; padding-top: 0.1em; \
         math-shift: compact\"><mi>𝑥</mi><mo>+</mo><mi>𝑦</mi></mrow></math>"
    );
    assert_eq!(
        extended("underline(z)"),
        "<math><mrow style=\"border-bottom: 0.05em solid; padding-bottom: 0.1em\">\
         <mi>𝑧</mi></mrow></math>"
    );
}

#[test]
fn nothing_is_reported_as_ignored() {
    let output = converter()
        .convert(
            "overline(x) cancel(y) frac(a, b, style: \"skewed\")",
            MathDisplay::Inline,
        )
        .unwrap();
    assert_eq!(output.warnings, Vec::<String>::new());
}

#[test]
fn a_cancel_is_a_line_from_corner_to_corner() {
    assert_eq!(
        extended("cancel(x)"),
        format!("<math><mrow style=\"{CANCEL}{RISING}\"><mi>𝑥</mi></mrow></math>")
    );
    assert_eq!(
        extended("cancel(x, inverted: #true)"),
        format!("<math><mrow style=\"{CANCEL}{FALLING}\"><mi>𝑥</mi></mrow></math>")
    );
    assert_eq!(
        extended("cancel(x, cross: #true)"),
        format!("<math><mrow style=\"{CANCEL}{RISING}, {FALLING}\"><mi>𝑥</mi></mrow></math>")
    );
}

#[test]
fn a_skewed_fraction_is_on_one_line() {
    assert_eq!(
        extended("frac(a, b, style: \"skewed\")"),
        "<math><mrow><msup><mrow></mrow><mi>𝑎</mi></msup>\
         <mo lspace=\"0\" rspace=\"0\">⁄</mo>\
         <msub><mrow></mrow><mi>𝑏</mi></msub></mrow></math>"
    );
}

#[test]
fn an_augment_draws_lines_between_cells() {
    assert_eq!(
        extended("mat(1, 2, 3; 4, 5, 6; augment: #(hline: 1, vline: -1))"),
        "<math><mrow><mo>(</mo><mtable>\
         <mtr><mtd style=\"border-bottom: 0.05em solid\"><mn>1</mn></mtd>\
         <mtd style=\"border-bottom: 0.05em solid; border-right: 0.05em solid\"><mn>2</mn></mtd>\
         <mtd style=\"border-bottom: 0.05em solid\"><mn>3</mn></mtd></mtr>\
         <mtr><mtd><mn>4</mn></mtd>\
         <mtd style=\"border-right: 0.05em solid\"><mn>5</mn></mtd>\
         <mtd><mn>6</mn></mtd></mtr>\
         </mtable><mo>)</mo></mrow></math>"
    );
}

#[test]
fn a_line_at_the_edge_is_on_the_outer_side() {
    let mathml = extended("mat(1, 2; 3, 4; augment: #(hline: (0, 2), vline: (0, 2)))");
    assert_eq!(
        mathml.matches("<mtd style=").collect::<Vec<_>>().len(),
        4,
        "{mathml}"
    );
    assert!(
        mathml.contains(
            "<mtd style=\"border-top: 0.05em solid; border-left: 0.05em solid\"><mn>1</mn>"
        )
    );
    assert!(mathml.contains(
        "<mtd style=\"border-bottom: 0.05em solid; border-right: 0.05em solid\"><mn>4</mn>"
    ));
}

#[test]
fn a_gap_is_half_on_each_side_that_faces_a_cell() {
    assert_eq!(
        extended("mat(1, 2; 3, 4; row-gap: #1em, column-gap: #2em)"),
        "<math><mrow><mo>(</mo><mtable>\
         <mtr><mtd style=\"padding-bottom: 0.5em; padding-right: 1em\"><mn>1</mn></mtd>\
         <mtd style=\"padding-bottom: 0.5em; padding-left: 1em\"><mn>2</mn></mtd></mtr>\
         <mtr><mtd style=\"padding-top: 0.5em; padding-right: 1em\"><mn>3</mn></mtd>\
         <mtd style=\"padding-top: 0.5em; padding-left: 1em\"><mn>4</mn></mtd></mtr>\
         </mtable><mo>)</mo></mrow></math>"
    );
    assert!(extended("vec(1, 2, gap: #1em)").contains("padding-bottom: 0.5em"));
    assert!(extended("cases(1, 2, gap: #1em)").contains("padding-top: 0.5em"));
}

#[test]
fn text_markup_goes_inside_mtext() {
    assert_eq!(
        extended("x + #[*b* _c_ `d`]"),
        "<math><mi>𝑥</mi><mo>+</mo><mtext><strong>b</strong></mtext>\
         <mspace width=\"0.2222em\"/><mtext><em>c</em></mtext>\
         <mspace width=\"0.2222em\"/><mtext><code>d</code></mtext></math>"
    );
    assert_eq!(
        extended("#highlight[a] #sub[b] #super[c] #strike[d]"),
        "<math><mtext><mark>a</mark></mtext><mspace width=\"0.2222em\"/>\
         <mtext><sub>b</sub></mtext><mspace width=\"0.2222em\"/>\
         <mtext><sup>c</sup></mtext><mspace width=\"0.2222em\"/>\
         <mtext><s>d</s></mtext></math>"
    );
}

#[test]
fn math_inside_text_markup_is_an_equation_of_its_own() {
    assert_eq!(
        extended("#[*a $y^2$ b*]"),
        "<math><mtext><strong>a <math><msup><mi>𝑦</mi><mn>2</mn></msup></math> b</strong>\
         </mtext></math>"
    );
}

#[test]
fn text_inside_markup_is_escaped() {
    assert_eq!(
        extended("#strong(\"<b> & c\")"),
        "<math><mtext><strong>&lt;b> &amp; c</strong></mtext></math>"
    );
}

#[test]
fn a_value_is_shown_as_code() {
    assert_eq!(
        extended("x = #(1, 2)"),
        "<math><mi>𝑥</mi><mo>=</mo><mtext><code>(1, 2)</code></mtext></math>"
    );
    assert_eq!(
        extended("#true"),
        "<math><mtext><code>true</code></mtext></math>"
    );
}

#[test]
fn a_link_keeps_its_address() {
    assert_eq!(
        extended("#link(\"https://example.com/?a=1&b=2\")[here]"),
        "<math><mtext><a href=\"https://example.com/?a=1&amp;b=2\">here</a></mtext></math>"
    );
    assert_eq!(
        extended("#[https://example.com]"),
        "<math><mtext><a href=\"https://example.com\">https://example.com</a></mtext></math>"
    );
}

#[test]
fn a_link_that_could_run_a_script_is_an_error() {
    for source in [
        "#link(\"javascript:alert(1)\")[x]",
        "#link(\"data:text/html,x\")[x]",
        "#link(\" javascript:alert(1)\")[x]",
    ] {
        let error = converter()
            .to_mathml(source, MathDisplay::Inline)
            .unwrap_err();
        assert!(error.to_string().contains("a link to"), "{source}: {error}");
    }
}

#[test]
fn quotes_follow_what_is_before_them() {
    let text = |source: &str| {
        extended(source)
            .replace("<mspace width=\"0.2222em\"/>", " ")
            .replace("<mtext>", "")
            .replace("</mtext>", "")
    };
    assert_eq!(text("f#['s]"), "<math><mi>𝑓</mi>’s</math>");
    assert_eq!(text("#[\"quoted\" text]"), "<math>“quoted” text</math>");
    assert_eq!(text("#[it's 5' tall]"), "<math>it’s 5′ tall</math>");
    assert_eq!(
        text("#['single' (\"nested\")]"),
        "<math>‘single’ (“nested”)</math>"
    );
}

#[test]
fn elements_that_make_a_block_stay_errors() {
    for source in ["#box[x]", "#heading[x]", "#[= Title]", "#[```\ncode\n```]"] {
        assert!(
            converter().to_mathml(source, MathDisplay::Inline).is_err(),
            "{source}"
        );
    }
}
