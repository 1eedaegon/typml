// typml as a Typst plugin: the MathML of an equation as a string.
//
//   #import "typml.typ": to-mathml
//   #to-mathml("a^2 + b^2 = c^2", block: true)

#let _typml = plugin("typml.wasm")

/// The MathML of an equation, written without its dollar signs.
#let to-mathml(source, block: false, extensions: false, preamble: "") = {
  let flags = ()
  if block { flags.push("block") }
  if extensions { flags.push("extensions") }
  let flags = if flags == () { "" } else { flags.join(",") }
  str(_typml.to_mathml(bytes(source), bytes(preamble), bytes(flags)))
}

/// The stylesheet that MathML from typml needs.
#let css = str(_typml.css())
