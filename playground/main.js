// The playground: converts as you type, with typml compiled to WebAssembly.
import { load } from "./typml.js";

const EXAMPLES = {
  "Quadratic formula": "x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)",
  "Sum": "sum_(i=1)^n i = (n(n+1))/2",
  "Matrix": "mat(a, b; c, d) vec(x, y) = vec(a x + b y, c x + d y)",
  "Cases": "f(x) = cases(x^2 &\"if\" x >= 0, -x &\"if\" x < 0)",
  "Aligned": "(a + b)^2 &= a^2 + 2 a b + b^2 \\\n(a - b)^2 &= a^2 - 2 a b + b^2",
  "Integral": "integral_(-oo)^oo e^(-x^2) dif x = sqrt(pi)",
  "Attention": "op(\"Attention\")(Q, K, V) = op(\"softmax\")((Q K^T) / sqrt(d_k)) V",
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
  source.value = params.get("s") ?? EXAMPLES["Quadratic formula"];
  block.checked = params.get("block") !== "0";
  extensions.checked = params.get("ext") === "1";
}

function writeAddress() {
  const params = new URLSearchParams({ s: source.value });
  if (!block.checked) params.set("block", "0");
  if (extensions.checked) params.set("ext", "1");
  history.replaceState(null, "", "#" + params);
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
    output.value = mathml;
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
  source.value = EXAMPLES[event.target.value];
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
