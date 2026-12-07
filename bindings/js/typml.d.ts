export interface Options {
  /** Display style, as `$ x $` in Typst. */
  block?: boolean;
}

export interface Settings {
  /** Typst markup that comes before every equation: `#set`, `#show`, `#let`. */
  preamble?: string;
  /** Write what Typst's MathML leaves out, such as the line of `overline`. */
  extensions?: boolean;
}

export interface Typml {
  toMathml(source: string, options?: Options): string;
  convert(source: string, options?: Options): { mathml: string; warnings: string[] };
  configure(settings?: Settings): void;
  readonly css: string;
}

export function load(
  wasm?: URL | string | Response | BufferSource | WebAssembly.Module,
): Promise<Typml>;
