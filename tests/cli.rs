//! The command line, run as a program.

use std::io::Write;
use std::process::{Command, Output, Stdio};

fn typml(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_typml"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn equations_given_as_arguments_are_written_one_per_line() {
    let output = typml(&["a^2", "x/y"], "");
    assert!(output.status.success());
    assert_eq!(
        stdout(&output),
        "<math><msup><mi>𝑎</mi><mn>2</mn></msup></math>\n\
         <math><mfrac><mi>𝑥</mi><mi>𝑦</mi></mfrac></math>\n"
    );
}

#[test]
fn the_output_is_the_library_s() {
    let source = "sum_(i=1)^n i = (n(n+1))/2";
    let output = typml(&["--block", source], "");
    let expected = typml::to_mathml(source, typml::MathDisplay::Block).unwrap();
    assert_eq!(stdout(&output), expected + "\n");
}

#[test]
fn without_arguments_one_equation_is_read_from_standard_input() {
    let output = typml(&[], "a &= b \\\n  &= c\n");
    let expected = typml::to_mathml("a &= b \\\n  &= c", typml::MathDisplay::Inline).unwrap();
    assert_eq!(stdout(&output), expected + "\n");
}

#[test]
fn an_equation_can_start_with_a_minus_sign() {
    let output = typml(&["-a + b"], "");
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).starts_with("<math><mo>−</mo>"));
    let output = typml(&["--", "--x"], "");
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn an_error_fails_with_its_message() {
    let output = typml(&["x", "foo(1)", "y"], "");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "error: unknown variable: foo\n");
    // The other equations are still converted.
    assert_eq!(stdout(&output).lines().count(), 2);
}

#[test]
fn warnings_go_to_standard_error() {
    let output = typml(&["overline(x)"], "");
    assert!(output.status.success());
    assert_eq!(
        stderr(&output),
        "warning: overline was ignored during MathML export\n"
    );
    let output = typml(&["--extensions", "overline(x)"], "");
    assert_eq!(stderr(&output), "");
    assert!(stdout(&output).contains("border-top"));
}

#[test]
fn options_with_files() {
    let directory = std::env::temp_dir().join(format!("typml-cli-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("math.typ"), "#let RR = $bb(R)$").unwrap();
    std::fs::write(directory.join("lib.typ"), "#let two = 2").unwrap();
    let preamble = directory.join("math.typ");
    let root = directory.to_str().unwrap();
    let output = typml(
        &[
            "--preamble",
            preamble.to_str().unwrap(),
            "--root",
            root,
            "x in RR, #import \"lib.typ\": two; #two",
        ],
        "",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("<mi>ℝ</mi>") && stdout(&output).contains("<mn>2</mn>"));

    let output = typml(&["--preamble", "/nonexistent/typml.typ", "x"], "");
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).starts_with("typml: cannot read /nonexistent/typml.typ"));
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn batch_reads_and_writes_json_lines() {
    let input = concat!(
        "\"a^2\"\n",
        "\n",
        "{\"source\": \"x \\\\ y\", \"block\": true}\n",
        "{\"block\": false, \"source\": \"\\ud835\\udc65\"}\n",
        "\"foo(1)\"\n",
        "\"overline(\\\"q\\\")\"\n",
        "not json\n",
        "{\"source\": \"x\", \"color\": 1}\n",
        "{\"block\": true}\n",
    );
    let output = typml(&["--batch"], input);
    assert!(output.status.success());
    let lines: Vec<String> = stdout(&output).lines().map(String::from).collect();
    assert_eq!(
        lines,
        [
            r#"{"mathml":"<math><msup><mi>𝑎</mi><mn>2</mn></msup></math>","warnings":[]}"#,
            r#"{"mathml":"<math display=\"block\"><mtable class=\"multiline-equation\"><mtr><mtd><mi>𝑥</mi></mtd></mtr><mtr><mtd><mi>𝑦</mi></mtd></mtr></mtable></math>","warnings":[]}"#,
            r#"{"mathml":"<math><mi>𝑥</mi></math>","warnings":[]}"#,
            r#"{"error":"unknown variable: foo"}"#,
            r#"{"mathml":"<math><mtext>q</mtext></math>","warnings":["overline was ignored during MathML export"]}"#,
            r#"{"error":"expected `\"` at character 1"}"#,
            r#"{"error":"unknown key \"color\""}"#,
            r#"{"error":"the object has no \"source\""}"#,
        ]
    );
}

#[test]
fn batch_block_option_is_the_default_display() {
    let output = typml(
        &["--batch", "--block"],
        "\"x\"\n{\"source\": \"y\", \"block\": false}\n",
    );
    let lines: Vec<String> = stdout(&output).lines().map(String::from).collect();
    assert!(lines[0].contains("display=\\\"block\\\""), "{}", lines[0]);
    assert!(!lines[1].contains("display="), "{}", lines[1]);
}

#[test]
fn batch_escapes_control_characters_in_its_output() {
    // A tab survives in the MathML of text, and has to be escaped in JSON.
    let output = typml(&["--batch"], "\"\\\"a\\tb\\\"\"\n");
    let line = stdout(&output);
    assert!(line.contains("&#x9;") || line.contains("\\t"), "{line}");
    assert!(!line.trim_end().contains('\t'), "{line}");
}

#[test]
fn help_version_css_and_wrong_options() {
    let output = typml(&["--help"], "");
    assert!(output.status.success() && stdout(&output).starts_with("Converts Typst math"));
    let output = typml(&["-V"], "");
    assert_eq!(
        stdout(&output),
        format!("typml {}\n", env!("CARGO_PKG_VERSION"))
    );
    let output = typml(&["--css"], "");
    assert_eq!(stdout(&output), typml::CSS);
    let output = typml(&["--bogus"], "");
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        stderr(&output),
        "typml: unknown option --bogus (see --help)\n"
    );
    let output = typml(&["--root"], "");
    assert_eq!(stderr(&output), "typml: --root needs a value\n");
    let output = typml(&["--batch", "x"], "");
    assert_eq!(output.status.code(), Some(2));
    let output = typml(&["--preamble", "/dev/null", "--extensions"], "x");
    assert!(output.status.success());
}

#[test]
fn a_wrong_preamble_stops_before_any_equation() {
    let directory = std::env::temp_dir().join(format!("typml-cli-bad-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("bad.typ"), "#let x = (").unwrap();
    let output = typml(
        &[
            "--preamble",
            directory.join("bad.typ").to_str().unwrap(),
            "x",
        ],
        "",
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).starts_with("typml: in the preamble: "),
        "{}",
        stderr(&output)
    );
    assert_eq!(stdout(&output), "");
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn packages_come_from_the_given_directory() {
    let packages = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/oracle/packages");
    let output = typml(
        &[
            "--packages",
            packages,
            "#import \"@local/helper:1.0.0\": unitnorm; unitnorm(u)",
        ],
        "",
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).contains("<mo>‖</mo>"));
}

#[test]
fn a_run_numbers_its_block_equations_in_order() {
    let directory = std::env::temp_dir().join(format!("typml-cli-numbers-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("math.typ"),
        "#set math.equation(numbering: \"(1)\")",
    )
    .unwrap();
    let preamble = directory.join("math.typ");
    let output = typml(
        &["--batch", "--preamble", preamble.to_str().unwrap()],
        "{\"source\": \"x\", \"block\": true}\n\"y\"\n{\"source\": \"z\", \"block\": true}\n",
    );
    let lines: Vec<String> = stdout(&output).lines().map(String::from).collect();
    assert!(lines[0].ends_with(",\"number\":\"(1)\"}"), "{}", lines[0]);
    assert!(!lines[1].contains("number"), "{}", lines[1]);
    assert!(lines[2].ends_with(",\"number\":\"(2)\"}"), "{}", lines[2]);
    std::fs::remove_dir_all(&directory).unwrap();
}
