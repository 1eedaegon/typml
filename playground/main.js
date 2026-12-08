// The playground: converts as you type, with typml compiled to WebAssembly.
import { load } from "./typml.js";

// `extensions: true` marks the examples that need the extensions to look right.
const EXAMPLES = {
  "Quadratic formula": { source: "x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)" },
  "Sum": { source: "sum_(i=1)^n i = (n(n+1))/2" },
  "Matrix": { source: "mat(a, b; c, d) vec(x, y) = vec(a x + b y, c x + d y)" },
  "Cases": { source: "f(x) = cases(x^2 &\"if\" x >= 0, -x &\"if\" x < 0)" },
  "Aligned": { source: "(a + b)^2 &= a^2 + 2 a b + b^2 \\\n(a - b)^2 &= a^2 - 2 a b + b^2" },
  "Gaussian integral": { source: "integral_(-oo)^oo e^(-x^2) dif x = sqrt(pi)" },
  "Attention": { source: "op(\"Attention\")(Q, K, V) = op(\"softmax\")((Q K^T) / sqrt(d_k)) V" },
  "Schrödinger equation": { source: "i planck (partial)/(partial t) Psi(bold(r), t) = hat(H) Psi(bold(r), t)" },
  "Maxwell's equations": { source: "nabla dot bold(E) &= rho / epsilon_0 \\\nnabla times bold(B) &= mu_0 (bold(J) + epsilon_0 (partial bold(E))/(partial t))" },
  "Einstein field equations": { source: "R_(mu nu) - 1/2 R g_(mu nu) + Lambda g_(mu nu) = (8 pi G)/c^4 T_(mu nu)" },
  "Euler–Lagrange equation": { source: "dif/(dif t) (partial L)/(partial dot(q)_i) - (partial L)/(partial q_i) = 0" },
  "Expectation value": { source: "lr(chevron.l psi | hat(H) | psi chevron.r) = sum_n E_n abs(c_n)^2" },
  "Tensor indices (hide)": { source: "T^(mu #hide[$nu$])_(#hide[$mu$] nu)", extensions: true },
  "Cancel": { source: "(cancel(x) y) / cancel(x) = y", extensions: true },
  "Colors": { source: "#text(fill: blue)[$bold(F)$] = m #text(fill: red)[$bold(a)$]", extensions: true },
  "Augmented matrix": { source: "mat(1, 0, 2; 0, 1, 3; augment: #2)", extensions: true },
  "Overline": { source: "overline(z_1 z_2) = overline(z_1) dot overline(z_2)", extensions: true },
};

const $ = (id) => document.getElementById(id);
const source = $("source");
const block = $("block");
const extensions = $("extensions");
const preview = $("preview");
const output = $("output");
const message = $("message");

const typml = await load();
$("typml-css").textContent = typml.css;

for (const name of Object.keys(EXAMPLES)) {
  $("examples").append(new Option(name, name));
}

// The equation and the options live in the address, so a link shows the same thing.
function readAddress() {
  const params = new URLSearchParams(location.hash.slice(1));
  source.value = params.get("s") ?? EXAMPLES["Quadratic formula"].source;
  block.checked = params.get("block") !== "0";
  extensions.checked = params.get("ext") === "1";
}

function writeAddress() {
  const params = new URLSearchParams({ s: source.value });
  if (!block.checked) params.set("block", "0");
  if (extensions.checked) params.set("ext", "1");
  history.replaceState(null, "", "#" + params);
}

// An accent is a combining mark with nothing before it in its element, so as text it lands on the
// `>` of the tag. It is shown as a character reference, which means the same to a browser.
function readable(mathml) {
  return mathml.replace(/(?<=>)\p{M}+/gu, (marks) =>
    [...marks].map((c) => `&#x${c.codePointAt(0).toString(16).toUpperCase()};`).join(""));
}

let configured = null;
function render() {
  if (configured !== extensions.checked) {
    typml.configure({ extensions: extensions.checked });
    configured = extensions.checked;
  }
  try {
    const { mathml, warnings } = typml.convert(source.value, { block: block.checked });
    preview.innerHTML = mathml;
    output.value = readable(mathml);
    message.textContent = warnings.join("\n");
    message.classList.remove("error");
  } catch (error) {
    message.textContent = error.message;
    message.classList.add("error");
  }
  writeAddress();
}

source.addEventListener("input", render);
block.addEventListener("change", render);
extensions.addEventListener("change", render);
$("examples").addEventListener("change", (event) => {
  if (!event.target.value) return;
  const example = EXAMPLES[event.target.value];
  source.value = example.source;
  extensions.checked = Boolean(example.extensions);
  event.target.value = "";
  render();
});
$("copy").addEventListener("click", async () => {
  await navigator.clipboard.writeText(output.value);
  $("copy").textContent = "Copied";
  setTimeout(() => ($("copy").textContent = "Copy"), 1200);
});

const version = document.querySelector('meta[name="typml-version"]');
if (version) $("version").textContent = version.content;

readAddress();
render();
