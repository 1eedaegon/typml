//! `import` and `include`. The expected output in `tests/oracle/import` is
//! what the Typst compiler writes with that directory as its root.

use typml::{Config, Converter, MathDisplay};

const CASES: &str = include_str!("oracle/import/cases.txt");
const EXPECTED: &str = include_str!("oracle/import/expected.txt");
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/oracle/import");

fn with_preamble(preamble: &str) -> Result<Converter, typml::Error> {
    Converter::new(Config {
        preamble: preamble.into(),
        root: Some(ROOT.into()),
        ..Config::default()
    })
}

fn convert(source: &str) -> Result<String, typml::Error> {
    with_preamble("")?.to_mathml(source, MathDisplay::Inline)
}

fn error(source: &str) -> String {
    convert(source).unwrap_err().to_string()
}

#[test]
fn imports_give_the_output_of_the_typst_compiler() {
    let cases: Vec<&str> = CASES.lines().collect();
    let expected: Vec<&str> = EXPECTED.lines().collect();
    assert_eq!(cases.len(), expected.len());
    assert!(cases.len() >= 14);

    let mut failures = Vec::new();
    for (case, expected) in cases.iter().zip(expected) {
        let source = case
            .strip_prefix('$')
            .and_then(|case| case.strip_suffix('$'))
            .unwrap();
        match convert(source) {
            Ok(mathml) if mathml == expected => {}
            Ok(mathml) => failures.push(format!("{case}\n  typst: {expected}\n  typml: {mathml}")),
            Err(error) => failures.push(format!("{case}\n  error: {error}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_file_imports_files_that_import_files() {
    // outer.typ imports inner.typ next to it and helpers.typ from the root,
    // and inner.typ imports deep/leaf.typ, which goes back up to helpers.typ.
    let nested = convert("#import \"nested/outer.typ\": both; both(y)").unwrap();
    let flat = convert("#import \"helpers.typ\": norm; norm(y) norm(y)").unwrap();
    assert_eq!(nested, flat);

    let leaf = convert("#import \"nested/deep/leaf.typ\": leafnorm; leafnorm(y)").unwrap();
    assert_eq!(
        leaf,
        convert("#import \"helpers.typ\": norm; norm(y)").unwrap()
    );
}

#[test]
fn a_preamble_can_import() {
    let converter =
        with_preamble("#import \"/nested/outer.typ\": both\n#import \"helpers.typ\": RR").unwrap();
    assert_eq!(
        converter
            .to_mathml("both(x) in RR", MathDisplay::Inline)
            .unwrap(),
        convert("#import \"helpers.typ\": norm, RR; norm(x) norm(x) in RR").unwrap()
    );
}

#[test]
fn a_file_does_not_see_the_variables_of_its_importer() {
    // `hidden` is defined in shown.typ and stays there, and the set rule
    // of that file does not reach the matrix after it.
    assert!(error("#include \"shown.typ\"; hidden").contains("unknown variable: hidden"));
    let mathml = convert("#include \"shown.typ\"; mat(3)").unwrap();
    assert!(
        mathml.contains("<mo>[</mo>") && mathml.contains("<mo>(</mo>"),
        "{mathml}"
    );
}

#[test]
fn a_cycle_is_an_error() {
    let message = error("#import \"cycle/a.typ\": a");
    assert!(message.contains("cyclic import"), "{message}");
}

#[test]
fn an_error_names_the_file_it_is_in() {
    let message = error("#import \"nested/outer.typ\": missing");
    assert!(
        message.contains("module does not contain `missing`"),
        "{message}"
    );

    let message = error("#import \"cycle/a.typ\": a");
    assert!(
        message.starts_with("in \"cycle/a.typ\": in \"cycle/b.typ\": "),
        "{message}"
    );
}

#[test]
fn no_path_leaves_the_root() {
    for source in [
        "#import \"../outside.typ\": x",
        "#import \"/../outside.typ\": x",
        "#import \"nested/../../outside.typ\": x",
        "#include \"../../Cargo.toml\"",
    ] {
        let message = error(source);
        assert!(
            message.contains("is outside of the root"),
            "{source}: {message}"
        );
    }
}

#[test]
fn a_missing_file_and_a_package_are_errors() {
    assert!(error("#import \"nothing.typ\": x").contains("cannot read \"nothing.typ\""));
    assert!(error("#import \"@preview/cetz:0.3.0\": x").contains("package"));
    assert!(error("#import 5: x").contains("expected path or module"));
}

#[test]
fn without_a_root_reading_a_file_is_an_error() {
    let message = typml::to_mathml("#import \"helpers.typ\": norm", MathDisplay::Inline)
        .unwrap_err()
        .to_string();
    assert!(message.contains("was given no root"), "{message}");
    // A module that is built in needs no file.
    assert_eq!(
        typml::to_mathml("#import calc: pow; #pow(2, 5)", MathDisplay::Inline).unwrap(),
        "<math><mn>32</mn></math>"
    );
}

#[test]
fn a_file_that_is_too_long_or_wrong_is_an_error() {
    let directory = std::env::temp_dir().join(format!("typml-import-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("long.typ"), "x".repeat(256 * 1024 + 1)).unwrap();
    std::fs::write(directory.join("wrong.typ"), "#let x = (").unwrap();
    std::fs::write(
        directory.join("deep.typ"),
        format!("#let x = {}1{}", "(".repeat(600), ")".repeat(600)),
    )
    .unwrap();
    let converter = Converter::new(Config {
        root: Some(directory.clone()),
        ..Config::default()
    })
    .unwrap();
    let error = |file: &str| {
        converter
            .to_mathml(&format!("#import \"{file}\": x"), MathDisplay::Inline)
            .unwrap_err()
            .to_string()
    };
    assert!(error("long.typ").contains("longer than 262144 bytes"));
    assert!(error("wrong.typ").starts_with("in \"wrong.typ\": "));
    assert!(error("deep.typ").contains("maximum parsing depth exceeded"));
    std::fs::remove_dir_all(&directory).unwrap();
}

#[test]
fn malformed_data_is_an_error_that_names_the_file() {
    let message = error("#json(\"data/bad.json\")");
    assert!(message.contains("failed to parse JSON"), "{message}");
    assert!(message.contains("bad.json"), "{message}");
    let message = error("#csv(\"data/ragged.csv\")");
    assert!(message.contains("failed to parse CSV"), "{message}");
    assert!(error("#csv(\"data/table.csv\", delimiter: \"ab\")").contains("single character"));
    assert!(error("#csv(\"data/table.csv\", delimiter: \"é\")").contains("ASCII"));
    assert!(error("#csv(\"data/table.csv\", row-type: str)").contains("`array` or `dictionary`"));
    assert!(error("#json(\"data/missing.json\")").contains("cannot read"));
    assert!(error("#json(\"../Cargo.toml\")").contains("root"));
}

#[test]
fn eval_sees_only_the_standard_library_and_its_scope() {
    assert_eq!(
        convert("#let a = 1; #eval(\"a\")").unwrap_err().to_string(),
        "unknown variable: a"
    );
    assert_eq!(
        convert("#eval(\"a + 1\", scope: (a: 1))").unwrap(),
        convert("2").unwrap()
    );
    assert_eq!(
        convert("#eval(\"x^2\", mode: \"math\")").unwrap(),
        convert("x^2").unwrap()
    );
    assert!(error("#eval(\"(\")").contains("unclosed"));
    let long = format!("#eval(\"{}\")", "1+".repeat(5000) + "1");
    assert!(error(&long).contains("eval of more than"));
}
