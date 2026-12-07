// Runs the comparison corpus through the WebAssembly module: every equation
// gives the MathML of the Typst compiler, and every equation the compiler
// rejects is an error. Run after scripts/build-bindings.sh.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { load } from "./dist/typml.js";

const corpus = (name) =>
  readFileSync(new URL(`../../tests/oracle/${name}`, import.meta.url), "utf8").split("\n").slice(0, -1);

/** The source and the display of a line of the corpus, `$ x $` or `$x$`. */
const equation = (line) => {
  const block = line.length > 3 && line.startsWith("$ ") && line.endsWith(" $");
  return [line.slice(1, -1), block];
};

const typml = await load();

test("every equation gives the output of the Typst compiler", () => {
  const cases = corpus("cases.txt");
  const expected = corpus("expected.txt");
  assert.equal(cases.length, expected.length);
  const failures = [];
  cases.forEach((line, i) => {
    const [source, block] = equation(line);
    try {
      const mathml = typml.toMathml(source, { block });
      if (mathml !== expected[i]) failures.push(`${line}\n  typst: ${expected[i]}\n  typml: ${mathml}`);
    } catch (error) {
      failures.push(`${line}\n  error: ${error.message}`);
    }
  });
  assert.deepEqual(failures.slice(0, 10), []);
});

test("what the Typst compiler rejects is an error", () => {
  const accepted = corpus("rejected.txt").filter((line) => {
    const [source, block] = equation(line);
    try {
      typml.toMathml(source, { block });
      return true;
    } catch {
      return false;
    }
  });
  assert.deepEqual(accepted, []);
});

test("code runs, deep nesting is an error and not a crash", () => {
  assert.equal(typml.toMathml("#calc.pow(2, 10)"), "<math><mn>1024</mn></math>");
  assert.equal(
    typml.toMathml("#let f(n) = if n == 0 { 0 } else { 1 + f(n - 1) }; #f(63)"),
    "<math><mn>63</mn></math>",
  );
  assert.throws(() => typml.toMathml("1/".repeat(600) + "1"), /nested more than 512 levels/);
  assert.throws(() => typml.toMathml("#" + "{".repeat(300) + "1" + "}".repeat(300)), /depth/);
  // The module still works after those errors.
  assert.equal(typml.toMathml("x"), "<math><mi>𝑥</mi></math>");
});

test("warnings, settings and the stylesheet", () => {
  assert.deepEqual(typml.convert("overline(x)"), {
    mathml: "<math><mi>𝑥</mi></math>",
    warnings: ["overline was ignored during MathML export"],
  });
  typml.configure({ preamble: "#let half = $1/2$", extensions: true });
  assert.equal(typml.toMathml("half"), "<math><mfrac><mn>1</mn><mn>2</mn></mfrac></math>");
  assert.match(typml.toMathml("overline(x)"), /border-top/);
  assert.throws(() => typml.configure({ preamble: "#let x = (" }), /in the preamble/);
  typml.configure();
  assert.throws(() => typml.toMathml("half"), /unknown variable: half/);
  assert.match(typml.css, /^\/\* Alignment \*\//);
  assert.match(typml.toMathml(""), /^<math>/);
});
