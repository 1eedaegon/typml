//! Packages, read from package directories. The expected output in
//! `tests/oracle/packages` is what the Typst compiler writes with that
//! directory as its package path.

use std::path::PathBuf;

use typml::{Config, Converter, MathDisplay};

const CASES: &str = include_str!("oracle/packages/cases.txt");
const EXPECTED: &str = include_str!("oracle/packages/expected.txt");
const REJECTED: &str = include_str!("oracle/packages/rejected.txt");
const PACKAGES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/oracle/packages");

fn source(case: &str) -> &str {
    case.strip_prefix('$')
        .and_then(|case| case.strip_suffix('$'))
        .unwrap()
}

fn converter(packages: Vec<PathBuf>) -> Converter {
    Converter::new(Config {
        packages,
        ..Config::default()
    })
    .unwrap()
}

fn convert(source: &str) -> Result<String, typml::Error> {
    converter(vec![PACKAGES.into()]).to_mathml(source, MathDisplay::Inline)
}

#[test]
fn packages_give_the_output_of_the_typst_compiler() {
    let expected: Vec<&str> = EXPECTED.lines().collect();
    assert_eq!(
        CASES.lines().count(),
        expected.len(),
        "run scripts/oracle.sh"
    );
    let mut failures = Vec::new();
    for (case, expected) in CASES.lines().zip(expected) {
        match convert(source(case)) {
            Ok(mathml) if mathml == expected => {}
            Ok(mathml) => failures.push(format!("{case}\n  typst: {expected}\n  typml: {mathml}")),
            Err(error) => failures.push(format!("{case}\n  error: {error}")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn what_the_typst_compiler_rejects_is_an_error() {
    for case in REJECTED.lines() {
        assert!(convert(source(case)).is_err(), "{case}");
    }
}

#[test]
fn errors_name_the_package_and_the_file() {
    let error = convert("#import \"@preview/demo:0.1.0\": missing")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("module does not contain `missing`"),
        "{error}"
    );
    let error = convert("#import \"@preview/nothing:0.1.0\": x")
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("`@preview/nothing:0.1.0` was not found"),
        "{error}"
    );
}

#[test]
fn without_package_directories_a_package_is_an_error() {
    let error = converter(Vec::new())
        .to_mathml("#import \"@preview/demo:0.1.0\": norm", MathDisplay::Inline)
        .unwrap_err()
        .to_string();
    assert!(error.contains("given no package directories"), "{error}");
}

#[test]
fn the_first_directory_that_has_the_package_wins() {
    let empty = std::env::temp_dir().join(format!("typml-no-packages-{}", std::process::id()));
    std::fs::create_dir_all(&empty).unwrap();
    let mathml = converter(vec![empty.clone(), PACKAGES.into()])
        .to_mathml(
            "#import \"@preview/demo:0.1.0\": norm; norm(v)",
            MathDisplay::Inline,
        )
        .unwrap();
    assert!(mathml.contains("‖"));
    std::fs::remove_dir_all(&empty).unwrap();
}

/// A package whose files try to leave it, and whose manifest is wrong.
#[test]
fn a_package_stays_in_its_directory_and_its_manifest_is_checked() {
    let directory = std::env::temp_dir().join(format!("typml-packages-{}", std::process::id()));
    let write = |path: &str, text: &str| {
        let path = directory.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("secret.typ", "#let secret = 1");
    write(
        "test/escape/0.1.0/typst.toml",
        "[package]\nname = \"escape\"\nversion = \"0.1.0\"\nentrypoint = \"lib.typ\"\n",
    );
    write(
        "test/escape/0.1.0/lib.typ",
        "#import \"../../../secret.typ\": secret",
    );
    write(
        "test/wrong/0.1.0/typst.toml",
        "[package]\nname = \"other\"\nversion = \"0.1.0\"\nentrypoint = \"lib.typ\"\n",
    );
    write("test/wrong/0.1.0/lib.typ", "#let x = 1");
    write(
        "test/bare/0.1.0/typst.toml",
        "[package]\nname = \"bare\"\nversion = \"0.1.0\"\n",
    );

    let converter = converter(vec![directory.clone()]);
    let error = |source: &str| {
        converter
            .to_mathml(source, MathDisplay::Inline)
            .unwrap_err()
            .to_string()
    };
    let message = error("#import \"@test/escape:0.1.0\": secret");
    assert!(message.contains("outside of the root"), "{message}");
    assert!(
        message.starts_with("in \"@test/escape:0.1.0/lib.typ\""),
        "{message}"
    );
    let message = error("#import \"@test/wrong:0.1.0\": x");
    assert!(message.contains("names another package"), "{message}");
    let message = error("#import \"@test/bare:0.1.0\": x");
    assert!(message.contains("has no entrypoint"), "{message}");
    std::fs::remove_dir_all(&directory).unwrap();
}
