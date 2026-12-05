//! No input may make the conversion panic: an error is the only way to fail.

use typml::MathDisplay::{Block, Inline};

const CASES: &str = include_str!("oracle/cases.txt");

/// A small deterministic generator, so that failures can be reproduced.
struct Random(u64);

impl Random {
    fn next(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

fn inner(case: &str) -> &str {
    case.trim_start_matches('$').trim_end_matches('$')
}

/// Removes, duplicates, swaps or splices pieces of the equations of the
/// corpus, which yields many inputs that are almost valid.
#[test]
fn mutated_equations_do_not_panic() {
    let cases: Vec<&str> = CASES.lines().map(inner).collect();
    let mut random = Random(0x9e3779b97f4a7c15);

    for case in &cases {
        let chars: Vec<char> = case.chars().collect();
        for _ in 0..12 {
            let mut mutated = chars.clone();
            for _ in 0..=random.next(3) {
                if mutated.is_empty() {
                    break;
                }
                let at = random.next(mutated.len());
                match random.next(4) {
                    0 => {
                        mutated.remove(at);
                    }
                    1 => mutated.insert(at, mutated[at]),
                    2 => {
                        let other = random.next(mutated.len());
                        mutated.swap(at, other);
                    }
                    _ => {
                        let donor = cases[random.next(cases.len())];
                        let donor: Vec<char> = donor.chars().collect();
                        if !donor.is_empty() {
                            let from = random.next(donor.len());
                            mutated.splice(at..at, donor[from..].iter().copied());
                        }
                    }
                }
            }
            let source: String = mutated.into_iter().collect();
            let display = if random.next(2) == 0 { Block } else { Inline };
            let _ = typml::to_mathml(&source, display);
        }
    }
}

/// The conversion recurses, so nesting must not exhaust the stack: beyond
/// its limits the result is an error.
#[test]
fn deep_nesting_does_not_overflow_the_stack() {
    let nested = |open: &str, close: &str, depth: usize| {
        format!("{}x{}", open.repeat(depth), close.repeat(depth))
    };
    for depth in [20, 40, 100, 300, 3000, 100_000] {
        let inputs = [
            nested("(", ")", depth),
            nested("sqrt(", ")", depth),
            nested("hat(", ")", depth),
            nested("mat(", ")", depth),
            nested("x^(", ")", depth),
            nested("x_", "", depth),
            nested("x^", "", depth),
            nested("1/", "", depth),
            nested("1/(1+", ")", depth),
            nested("#(", ")", depth),
        ];
        for input in &inputs {
            if input.len() <= 256 * 1024 {
                let _ = typml::to_mathml(input, Block);
            }
        }
    }
}

#[test]
fn nesting_within_the_limit_is_converted() {
    let continued_fraction = format!("{}x{}", "1/(1+".repeat(60), ")".repeat(60));
    let mathml = typml::to_mathml(&continued_fraction, Block).unwrap();
    assert_eq!(mathml.matches("<mfrac>").count(), 60);
}

#[test]
fn nesting_beyond_the_limit_is_an_error() {
    let fractions = format!("{}x", "1/".repeat(1000));
    let error = typml::to_mathml(&fractions, Block).unwrap_err();
    assert!(
        error.to_string().contains("nested more than 512 levels"),
        "{error}"
    );
}

#[test]
fn a_source_beyond_the_limit_is_an_error() {
    let long = "x + ".repeat(70_000);
    let error = typml::to_mathml(&long, Block).unwrap_err();
    assert!(error.to_string().contains("longer than"), "{error}");
}

#[test]
fn a_long_flat_equation_is_converted() {
    let long = format!("{}x", "x + ".repeat(20_000));
    let mathml = typml::to_mathml(&long, Block).unwrap();
    assert_eq!(mathml.matches("<mo>+</mo>").count(), 20_000);
}

/// Code can loop and recurse, so it runs within limits on time, memory and
/// nesting. Beyond them the result is an error.
#[test]
fn runaway_code_is_an_error() {
    let cases = [
        ("#while true {}", "too long"),
        ("#let f(n) = f(n + 1); #f(0)", "call depth"),
        (
            "#let x = $a$; #for i in range(100) { x = x + x }; #x",
            "too large",
        ),
        (
            "#let x = $a$; #for i in range(100) { x = $(#x #x)$ }; #x",
            "too large",
        ),
        (
            "#let x = $a$; #for i in range(5000) { x = $sqrt(#x)$ }; #x",
            "nested",
        ),
        (
            "#let x = (); #for i in range(5000) { x = (x,) }; #x.len()",
            "nested",
        ),
        ("#(\"ab\" * 100000000)", "too large"),
        ("#((1, 2) * 100000000).len()", "too large"),
        ("#range(100000000).len()", "too large"),
        ("#range(100000).map(i => range(100000)).len()", ""),
    ];
    for (source, expected) in cases {
        let error = typml::to_mathml(source, Inline).unwrap_err().to_string();
        assert!(error.contains(expected), "{source}: {error}");
    }
}

#[test]
fn warnings_name_what_was_left_out() {
    let warnings = |source| typml::convert(source, Inline).unwrap().warnings;
    assert_eq!(warnings("x + y"), Vec::<String>::new());
    assert_eq!(
        warnings("overline(x)"),
        ["overline was ignored during MathML export"]
    );
    assert_eq!(
        warnings("underline(x)"),
        ["underline was ignored during MathML export"]
    );
    assert_eq!(
        warnings("cancel(x)"),
        ["cancel was ignored during MathML export"]
    );
    assert_eq!(
        warnings("frac(a, b, style: \"skewed\")"),
        ["skewed fraction was ignored during MathML export"]
    );
    assert_eq!(warnings("mat(a \\ b)"), ["linebreaks are ignored in cells"]);
    assert_eq!(
        warnings("vec(a \\ b)"),
        ["linebreaks are ignored in elements"]
    );
    assert_eq!(
        warnings("cases(a \\ b)"),
        ["linebreaks are ignored in branches"]
    );
}
