// typml for JavaScript: Typst math to MathML, through WebAssembly.
//
//   import { load } from "typml";
//   const typml = await load();
//   typml.toMathml("a^2 + b^2 = c^2", { block: true });

const encoder = new TextEncoder();
const decoder = new TextDecoder();

/**
 * Loads the module. `wasm` is where typml.wasm is, as a URL, a path for
 * Node, the bytes or a compiled module; next to this file by default.
 */
export async function load(wasm = new URL("./typml.wasm", import.meta.url)) {
  const { instance } = await instantiate(wasm);
  return new Typml(instance.exports);
}

async function instantiate(wasm) {
  if (wasm instanceof WebAssembly.Module) {
    return { instance: await WebAssembly.instantiate(wasm, {}) };
  }
  if (wasm instanceof URL && wasm.protocol === "file:") {
    const { readFile } = await import("node:fs/promises");
    wasm = await readFile(wasm);
  } else if (typeof wasm === "string" || wasm instanceof URL) {
    wasm = await fetch(wasm);
  }
  if (typeof Response !== "undefined" && wasm instanceof Response) {
    wasm = await wasm.arrayBuffer();
  }
  return WebAssembly.instantiate(wasm, {});
}

class Typml {
  #exports;

  constructor(exports) {
    this.#exports = exports;
  }

  /** The MathML of an equation, written without its dollar signs. */
  toMathml(source, options = {}) {
    return this.convert(source, options).mathml;
  }

  /** The MathML of an equation and the warnings of its conversion. */
  convert(source, { block = false } = {}) {
    const [mathml, ...warnings] = this.#call("convert", source, block ? 1 : 0).split("\0");
    return { mathml, warnings };
  }

  /**
   * Settings for the conversions that follow: Typst markup that comes
   * before every equation, and whether to write what Typst's MathML
   * leaves out.
   */
  configure({ preamble = "", extensions = false } = {}) {
    this.#call("configure", preamble, extensions ? 1 : 0);
  }

  /** The stylesheet that MathML from typml needs, once per page. */
  get css() {
    return this.#answer(this.#exports.css());
  }

  #call(name, text, flag) {
    const bytes = encoder.encode(text);
    const ptr = this.#exports.alloc(bytes.length);
    new Uint8Array(this.#exports.memory.buffer, ptr, bytes.length).set(bytes);
    return this.#answer(this.#exports[name](ptr, bytes.length, flag));
  }

  #answer(status) {
    const memory = this.#exports.memory.buffer;
    const text = decoder.decode(
      new Uint8Array(memory, this.#exports.result_ptr(), this.#exports.result_len()),
    );
    if (status !== 0) throw new Error(text);
    return text;
  }
}
