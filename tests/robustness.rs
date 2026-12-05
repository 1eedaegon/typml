//! No input may make the conversion panic: an error is the only way to fail.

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
            let _ = typml::to_mathml(&source, random.next(2) == 0);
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
                let _ = typml::to_mathml(input, true);
            }
        }
    }
}

#[test]
fn nesting_within_the_limit_is_converted() {
    let continued_fraction = format!("{}x{}", "1/(1+".repeat(60), ")".repeat(60));
    let mathml = typml::to_mathml(&continued_fraction, true).unwrap();
    assert_eq!(mathml.matches("<mfrac>").count(), 60);
}

#[test]
fn nesting_beyond_the_limit_is_an_error() {
    let fractions = format!("{}x", "1/".repeat(1000));
    let error = typml::to_mathml(&fractions, true).unwrap_err();
    assert!(
        error.to_string().contains("nested more than 512 levels"),
        "{error}"
    );
}

#[test]
fn a_source_beyond_the_limit_is_an_error() {
    let long = "x + ".repeat(70_000);
    let error = typml::to_mathml(&long, true).unwrap_err();
    assert!(error.to_string().contains("longer than"), "{error}");
}

#[test]
fn a_long_flat_equation_is_converted() {
    let long = format!("{}x", "x + ".repeat(20_000));
    let mathml = typml::to_mathml(&long, true).unwrap();
    assert_eq!(mathml.matches("<mo>+</mo>").count(), 20_000);
}
