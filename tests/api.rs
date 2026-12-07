//! The public interface apart from the output itself, which tests/oracle.rs
//! compares with the Typst compiler.

use typml::MathDisplay::{Block, Inline};
use typml::{Config, Converter, Error, Output};

#[test]
fn block_and_inline_differ_in_the_display_attribute_and_in_the_style() {
    let inline = typml::to_mathml("sum_i x_i", Inline).unwrap();
    let block = typml::to_mathml("sum_i x_i", Block).unwrap();
    assert!(inline.starts_with("<math><msub>"), "{inline}");
    assert!(
        block.starts_with("<math display=\"block\"><munder>"),
        "{block}"
    );
}

#[test]
fn space_around_the_source_is_not_part_of_the_equation() {
    let plain = typml::to_mathml("x + y", Inline).unwrap();
    assert_eq!(typml::to_mathml("  x + y \n", Inline).unwrap(), plain);
}

#[test]
fn a_line_break_in_the_source_is_a_space() {
    let one_line = typml::to_mathml("x &= 1 \\ y &= 2", Block).unwrap();
    assert_eq!(
        typml::to_mathml("x &= 1 \\\n  y &= 2", Block).unwrap(),
        one_line
    );
    assert_eq!(
        typml::to_mathml("a +\nb", Inline).unwrap(),
        "<math><mi>𝑎</mi><mo>+</mo><mi>𝑏</mi></math>"
    );
}

/// Checked by hand against Typst 0.15.1, because the corpus holds one
/// equation per line.
#[test]
fn a_blank_line_in_a_content_block_is_left_out_with_a_warning() {
    let output = typml::convert("#[a\n\nb]", Inline).unwrap();
    assert_eq!(
        output.mathml,
        "<math><mtext>a</mtext><mtext>b</mtext></math>"
    );
    assert_eq!(output.warnings, ["parbreak was ignored during HTML export"]);

    let output = typml::convert("#[a\nb]", Inline).unwrap();
    assert_eq!(
        output.mathml,
        "<math><mtext>a</mtext><mspace width=\"0.2222em\"/><mtext>b</mtext></math>"
    );
}

#[test]
fn convert_and_to_mathml_agree() {
    let output = typml::convert("a/b", Block).unwrap();
    assert_eq!(output.mathml, typml::to_mathml("a/b", Block).unwrap());
    assert!(output.warnings.is_empty());
}

#[test]
fn an_error_says_what_is_wrong() {
    let error = typml::to_mathml("nope", Inline).unwrap_err();
    assert_eq!(error.to_string(), "unknown variable: nope");
    let error: Box<dyn std::error::Error> = Box::new(error);
    assert_eq!(error.to_string(), "unknown variable: nope");
}

#[test]
fn the_stylesheet_names_every_class_the_output_uses() {
    let sources = [
        "a &= b \\ c &= d",
        "mat(1, 2; 3, 4)",
        "mat(align: #left, 1; 2)",
        "mat(align: #right, 1; 2)",
        "mat(a &= b, c; d, e &= f &= g)",
        "cases(a, b)",
        "#[#set math.accent(dotless: false); $hat(i)$]",
    ];
    let mut classes = std::collections::BTreeSet::new();
    for source in sources {
        let mathml = typml::to_mathml(source, Block).unwrap();
        for attribute in mathml.split("class=\"").skip(1) {
            let value = attribute.split('"').next().unwrap();
            classes.extend(value.split(' ').map(str::to_string));
        }
    }
    assert!(classes.len() >= 8, "{classes:?}");
    for class in classes {
        assert!(
            typml::CSS.contains(&format!(".{class}")),
            "{class} is not in the stylesheet"
        );
    }
}

#[test]
fn the_types_can_cross_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Converter>();
    assert_send_sync::<Config>();
    assert_send_sync::<Output>();
    assert_send_sync::<Error>();
}

#[test]
fn conversions_on_many_threads_give_the_same_output() {
    let converter = Converter::new(Config {
        preamble: "#let two = 2".into(),
        ..Config::default()
    })
    .unwrap();
    let sources = [
        "two x^2 + 1",
        "sum_(i=1)^n i",
        "#range(3).map(str).join()",
        "mat(1, 2; 3, 4)",
    ];
    let expected: Vec<String> = sources
        .iter()
        .map(|source| converter.to_mathml(source, Block).unwrap())
        .collect();

    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..50 {
                    for (source, expected) in sources.iter().zip(&expected) {
                        assert_eq!(&converter.to_mathml(source, Block).unwrap(), expected);
                    }
                }
            });
        }
    });
}

#[test]
fn a_mathml_element_cannot_run_a_script() {
    for source in [
        "#html.elem(\"mi\", attrs: (onclick: \"alert(1)\"))[x]",
        "#html.elem(\"mrow\", attrs: (OnMouseOver: \"alert(1)\"), $x$)",
        "#html.elem(\"mrow\", attrs: (href: \"javascript:alert(1)\"), $x$)",
        "#html.elem(\"mrow\", attrs: (\"xlink:href\": \"data:text/html,x\"), $x$)",
    ] {
        let error = typml::to_mathml(source, Inline).unwrap_err();
        assert!(
            error.to_string().starts_with("not supported"),
            "{source}: {error}"
        );
    }
    let linked = "#html.elem(\"mrow\", attrs: (href: \"https://example.com\"), $x$)";
    assert!(typml::to_mathml(linked, Inline).is_ok());
}

#[test]
fn an_html_element_that_is_not_mathml_is_an_error() {
    for source in [
        "#html.elem(\"script\")[alert(1)]",
        "#html.elem(\"div\")[x]",
        "#html.elem(\"MI\")[x]",
    ] {
        let error = typml::to_mathml(source, Inline).unwrap_err();
        assert!(
            error.to_string().starts_with("not supported"),
            "{source}: {error}"
        );
    }
}
