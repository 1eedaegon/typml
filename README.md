# typml

Converts Typst math to MathML Core without the Typst compiler. Give it the source of an equation and it returns the `<math>` element that `typst compile --format html` writes for it, so a static site generator can render Typst equations at build time and ship no script.

[Convert](#convert-an-equation) · [Stylesheet](#include-the-stylesheet) · [Code](#code-in-equations) · [Limits](#limits) · [Not converted](#what-is-not-converted) · [Verification](#verification) · [한국어](README.ko.md)

## Convert an equation

Pass the source without its dollar signs. Typst tells a block equation (`$ x $`) from an inline one (`$x$`) by the spaces inside the dollar signs, so say which one it is.

```rust
use typml::MathDisplay;

let mathml = typml::to_mathml("x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)", MathDisplay::Block)?;
let inline = typml::to_mathml("a^2 + b^2", MathDisplay::Inline)?;
```

`convert` also returns warnings, in the words of the Typst compiler:

```rust
let output = typml::convert("overline(x)", MathDisplay::Inline)?;
assert_eq!(output.warnings, ["overline was ignored during MathML export"]);
```

To try it from a shell:

```sh
cargo run --example convert -- 'sum_(i=1)^n i = (n(n+1))/2'
```

## Include the stylesheet

MathML Core has no attributes for the alignment of table cells, so multi-line equations, matrices and `cases` carry classes. `typml::CSS` holds the rules that give them their meaning. It is the stylesheet Typst writes into its own HTML export (1.5 KB). Include it once per page.

```rust
let page = format!("<style>{}</style>{}", typml::CSS, mathml);
```

## Code in equations

An equation can contain code after a `#`, as long as it needs nothing from a document around it.

```typ
#let sq(x) = $#x^2$; sq(a) + sq(b) = #calc.pow(3, 2)
mat(..#range(3).map(i => range(3).map(j => if i == j { 1 } else { 0 })))
```

| Part of the language | What works |
| --- | --- |
| Values | none, auto, booleans, integers, floats, strings, lengths, ratios, angles, arrays, dictionaries, content, symbols, functions |
| Expressions | arithmetic, comparison, `and`, `or`, `not`, `in`, assignment, field access, calls with named and spread arguments, method calls |
| Statements | `let` with names, `_` and destructuring of arrays, `if`, `for`, `while`, `break`, `continue`, `return`, `context` |
| Functions | `let f(x, y: 1) = ..`, `x => ..`, closures, recursion |
| Blocks | `{ .. }`, `[ .. ]` with text, escapes, nested equations and code |
| Library | `h`, `text`, `str`, `int`, `float`, `range`, `repr`, `assert`, `upper`, `lower`, `linebreak`, the modules `math`, `sym`, `calc` and `std` |
| Methods | arrays: `len first last at slice contains rev join sum product map filter any all fold enumerate zip flatten`; strings: `len first last contains starts-with ends-with rev trim split replace clusters`; dictionaries: `len at keys values pairs` |

## Limits

The conversion never panics on input, and it does not run unbounded. These are errors:

| Limit | Value |
| --- | --- |
| Length of the source | 256 KiB |
| Nesting of the syntax, of evaluation and of values | 512 levels |
| Expressions evaluated by code | 100,000 |
| Depth of function calls | 64 |
| Size of the values code builds | about 2 million nodes copied |

An equation that contains code, is longer than 4 KiB or nested deeper than 32 levels is converted on a thread of its own with a larger stack. On WebAssembly there are no threads, and such an equation is an error.

## What is not converted

Each of these returns an error. None of them returns different output than Typst.

| Not converted | Reason |
| --- | --- |
| `*strong*`, `_emph_`, raw text, links, lists, smart quotes, `box`, `block`, `highlight`, `footnote` | Typst writes HTML elements into the equation |
| Arrays, booleans, lengths and other values shown as they are: `#(1, 2)`, `#true` | Typst shows them as highlighted code, which is HTML |
| Text with a tab, two spaces in a row or a space at its end | Typst protects the whitespace with a `span` |
| `lorem`, `numbering`, `upper` and `lower` on content | not implemented |
| `set`, `show`, `import`, `include`, argument sinks, named patterns, methods that change an array in place | not implemented |
| Everything that needs the document: labels that are referenced, counters, state, queries | there is no document |

Layout elements that Typst leaves out of HTML, such as `rect`, `v` and `align`, are left out here too, with the same warning.

## Verification

`scripts/oracle.sh` compiles every equation of `tests/oracle/cases.txt` with the Typst compiler and stores the MathML. `cargo test` compares.

| Check | Scope |
| --- | --- |
| Same output | 2,231 equations give byte for byte the MathML of Typst 0.15.1 |
| Same rejections | 118 equations that Typst rejects are errors |
| No HTML | 50 equations for which Typst writes HTML into the equation are errors |
| Known gaps | 3 equations that are valid in Typst and not implemented are errors |
| Stylesheet | `typml::CSS` equals the stylesheet in Typst's output |
| No panic | about 27,000 mutations of the corpus, nesting up to 100,000 levels, and code that loops, recurses or doubles its values without end |
| Size | a release build of `examples/convert` is 0.57 MB larger than a program that only prints its arguments, with `opt-level = "s"` and LTO; the same program with math-core 0.9 for LaTeX is 0.22 MB larger |
| Speed | about 5 µs per equation without code and 35 µs with code, on a laptop under load |

Not tested: how browsers render the output, other versions of Typst, WebAssembly, and operating systems other than macOS.

## License

Apache-2.0. Parts are ported from [Typst](https://github.com/typst/typst), see [NOTICE](NOTICE).
