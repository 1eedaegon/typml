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
    for source in ["#heading[x]", "#[= Title]", "#[```\ncode\n```]"] {
        assert!(
            converter().to_mathml(source, MathDisplay::Inline).is_err(),
            "{source}"
        );
    }
}

fn numbered(preamble: &str, extensions: bool) -> Converter {
    Converter::new(Config {
        preamble: preamble.into(),
        extensions,
        ..Config::default()
    })
    .unwrap()
}

#[test]
fn block_equations_are_numbered_in_order_when_the_preamble_asks() {
    let converter = numbered("#set math.equation(numbering: \"(1)\")", true);
    let mut document = typml::Document::default();
    let mut next = |source: &str, display| {
        converter
            .convert_in(source, display, &mut document)
            .unwrap()
    };
    let first = next("x", MathDisplay::Block);
    let inline = next("y", MathDisplay::Inline);
    let second = next("z", MathDisplay::Block);
    assert_eq!(first.number.as_deref(), Some("(1)"));
    assert_eq!(inline.number, None);
    assert_eq!(second.number.as_deref(), Some("(2)"));
    assert_eq!(inline.mathml, "<math><mi>𝑦</mi></math>");
    assert_eq!(
        first.mathml,
        "<math display=\"block\"><mtable style=\"width: 100%\"><mtr>\
         <mtd style=\"padding: 0; text-align: left; justify-items: start\">\
         <mphantom><mtext>(1)</mtext></mphantom></mtd>\
         <mtd style=\"padding: 0; width: 100%; math-depth: inherit; math-style: inherit; \
         math-shift: inherit\"><mi>𝑥</mi></mtd>\
         <mtd style=\"padding: 0; text-align: right; justify-items: end\"><mtext>(1)</mtext></mtd>\
         </mtr></mtable></math>"
    );
    assert_eq!(document.count(), 2);
}

#[test]
fn without_extensions_the_number_is_returned_and_the_mathml_is_typsts() {
    let converter = numbered("#set math.equation(numbering: \"1.a\")", false);
    let mut document = typml::Document::default();
    let output = converter
        .convert_in("x", MathDisplay::Block, &mut document)
        .unwrap();
    assert_eq!(output.number.as_deref(), Some("1"));
    assert_eq!(output.mathml, "<math display=\"block\"><mi>𝑥</mi></math>");
}

#[test]
fn nothing_is_numbered_without_numbering_or_through_convert() {
    let mut document = typml::Document::default();
    let output = numbered("", true)
        .convert_in("x", MathDisplay::Block, &mut document)
        .unwrap();
    assert_eq!(output.number, None);
    assert_eq!(document.count(), 0);
    let output = numbered("#set math.equation(numbering: \"(1)\")", true)
        .convert("x", MathDisplay::Block)
        .unwrap();
    assert_eq!(output.number, None);
    assert!(!output.mathml.contains("mtext"));
}

#[test]
fn numbering_can_be_a_function_and_turned_off_again() {
    let converter = numbered("#set math.equation(numbering: n => [Eq. #(n * 10)])", true);
    let mut document = typml::Document::default();
    let output = converter
        .convert_in("x", MathDisplay::Block, &mut document)
        .unwrap();
    assert_eq!(output.number.as_deref(), Some("Eq. 10"));
    let converter = numbered(
        "#set math.equation(numbering: \"(1)\")\n#set math.equation(numbering: none)",
        true,
    );
    let output = converter
        .convert_in("x", MathDisplay::Block, &mut document)
        .unwrap();
    assert_eq!(output.number, None);
}

#[test]
fn a_numbered_multi_line_equation_keeps_its_row_gaps() {
    let converter = numbered("#set math.equation(numbering: \"(1)\")", true);
    let mut document = typml::Document::default();
    let mathml = converter
        .convert_in("a &= b \\ c &= d", MathDisplay::Block, &mut document)
        .unwrap()
        .mathml;
    assert_eq!(
        mathml.matches("padding-bottom: 0.5em").count(),
        2,
        "{mathml}"
    );
}

#[test]
fn hidden_content_keeps_its_room_as_a_phantom() {
    assert_eq!(
        extended("T^(a #hide[$b$])"),
        "<math><msup><mi>𝑇</mi><mrow><mi>𝑎</mi><mspace width=\"0.2222em\"/>\
         <mphantom><mi>𝑏</mi></mphantom></mrow></msup></math>"
    );
    // Typst drops it, and so does the output without extensions.
    assert_eq!(
        typml::to_mathml("T^(a #hide[$b$])", MathDisplay::Inline).unwrap(),
        "<math><msup><mi>𝑇</mi><mrow><mi>𝑎</mi><mspace width=\"0.2222em\"/>\
         </mrow></msup></math>"
    );
}

#[test]
fn a_fill_colors_its_body() {
    assert_eq!(
        extended("#text(fill: red)[x] + y"),
        "<math><mrow style=\"color: #ff4136\"><mtext>x</mtext></mrow><mo>+</mo><mi>𝑦</mi></math>"
    );
    assert_eq!(
        extended("x^#text(fill: rgb(10, 20, 30, 50%), $2$)"),
        "<math><msup><mi>𝑥</mi><mrow style=\"color: #0a141e80\"><mn>2</mn></mrow></msup></math>"
    );
    assert_eq!(
        extended("#text(fill: luma(50%), $x$) #text(fill: rgb(\"#abc\"), $y$)"),
        "<math><mrow style=\"color: #808080\"><mi>𝑥</mi></mrow>\
         <mrow style=\"color: #aabbcc\"><mi>𝑦</mi></mrow></math>"
    );
    // A color written another way is left out, as Typst leaves out all.
    assert_eq!(
        extended("#text(fill: cmyk(10%, 0%, 0%, 0%), $x$)"),
        "<math><mi>𝑥</mi></math>"
    );
}

#[test]
fn box_pad_and_move_are_an_mpadded() {
    assert_eq!(
        extended("a #pad(x: 1em)[$b$] c"),
        "<math><mi>𝑎</mi><mspace width=\"0.2222em\"/>\
         <mpadded style=\"padding: 0 1em 0 1em\"><mi>𝑏</mi></mpadded>\
         <mspace width=\"0.2222em\"/><mi>𝑐</mi></math>"
    );
    // A move keeps the room the body takes: right and down by attributes,
    // left by CSS, since browsers ignore a negative lspace.
    assert_eq!(
        extended("#move(dx: 1em, dy: 2pt)[$b$]"),
        "<math><mpadded lspace=\"1em\" voffset=\"-2pt\"><mi>𝑏</mi></mpadded></math>"
    );
    assert_eq!(
        extended("#move(dx: -0.5em)[$b$]"),
        "<math><mpadded style=\"position: relative; left: -0.5em\"><mi>𝑏</mi></mpadded></math>"
    );
    assert_eq!(
        extended("#box(width: 3em, baseline: 0.3em, fill: yellow, inset: (x: 2pt), $b$)"),
        "<math><mpadded width=\"3em\" voffset=\"-0.3em\" \
         style=\"padding: 0 2pt 0 2pt; background-color: #ffdc00\"><mi>𝑏</mi></mpadded></math>"
    );
}

#[test]
fn without_extensions_box_pad_and_move_are_typsts() {
    let plain = Converter::new(Config::default()).unwrap();
    let pad = plain.to_mathml("x^#pad(x: 1em, $b$)", MathDisplay::Inline);
    assert_eq!(pad.unwrap(), "<math><msup><mi>𝑥</mi></msup></math>");
    let boxed = plain.to_mathml("#box[b]", MathDisplay::Inline).unwrap_err();
    assert!(boxed.to_string().contains("`box`"), "{boxed}");
}
