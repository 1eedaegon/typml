// Runs the comparison corpus through the plugin, from a Typst document.
// Compile with the repository as the root after scripts/build-bindings.sh:
// typst compile --root . bindings/typst/test.typ /tmp/typml-plugin.pdf
#import "dist/typml.typ": to-mathml, css

#let lines(name) = read("/tests/oracle/" + name).split("\n").filter(line => line != "")
#let cases = lines("cases.txt")
#let expected = lines("expected.txt")
#assert.eq(cases.len(), expected.len())

#for (line, mathml) in cases.zip(expected) {
  let block = line.len() > 3 and line.starts-with("$ ") and line.ends-with(" $")
  let source = line.slice(1, -1)
  assert.eq(to-mathml(source, block: block), mathml, message: line)
}

#assert.eq(to-mathml("half", preamble: "#let half = $1/2$"), "<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math>")
#assert(to-mathml("overline(x)", extensions: true).contains("border-top"))
#assert(css.starts-with("/* Alignment */"))

#cases.len() equations give the output of the Typst compiler.
