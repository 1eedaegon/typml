# typml

Typst 수식을 MathML로 바꾸는 Rust 라이브러리입니다. Typst 컴파일러가 들어 있지 않아서, 정적 사이트 생성기가 빌드할 때 `$x^2$`를 `<math>` 요소로 바꾸는 용도로 가볍게 쓸 수 있습니다. 페이지에는 스크립트가 필요 없습니다.

출력은 `typst compile --format html`이 같은 수식에 대해 쓰는 것과 같습니다.

[English](README.md)

## 비교

| | typml | Typst 0.15.1 컴파일러 | typml WebAssembly | Typlet 0.2.0 | math-core 0.9 |
| --- | --- | --- | --- | --- | --- |
| 입력 | Typst | Typst | Typst | Typst | LaTeX |
| 실행 환경 | Rust | Rust | JavaScript, Typst | JavaScript | Rust |
| Rust 프로그램에 더해지는 크기 | 0.73 MB | 20.10 MB | | | 0.22 MB |
| 같은 크기, `regex`·`lorem` 기능 포함 | 1.66 MB | | | | |
| 처음부터 릴리스 빌드 | 20초 | 242초 | | | 10초 |
| Zola (math-core 포함) | 44.92 MB | 68.59 MB | | | |
| 내려받는 크기 (gzip) | | | 280 KB | 84 KB | |
| 수식당 시간, 코드 없는 27개 | 44.1 µs | 188.0 µs | 64.4 µs | 79.9 µs | |
| 수식당 시간, 코드 있는 2개 | 90.6 µs | 181.3 µs | | | |
| 최대 메모리, 27개짜리 300페이지 | 4.5 MB | 31.4 MB | | | |
| `typst compile`과 같은 MathML, 7,365개 중 | 7,365 | 7,365 | 7,365 | 6,854 | |
| 그 7,365개 중 오류 | 0 | 0 | 0 | 392 | |
| 측정 조건 | aarch64-apple-darwin, rustc 1.99.1, Node 26.13.1, `opt-level = "s"`, LTO, 5회 중앙값 | | | | |

## 사용

`cargo add typml`로 추가합니다.

```rust
use typml::MathDisplay;

let mathml = typml::to_mathml("x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)", MathDisplay::Block)?;
let page = format!("<style>{}</style>{mathml}", typml::CSS);
```

수식은 달러 기호 없이 넘깁니다. `Block`은 `$ x $`, `Inline`은 `$x$`입니다. `typml::CSS`는 행렬과 여러 줄 수식을 정렬하는 1.5 KB 스타일시트로, 페이지에 한 번만 넣으면 됩니다.

수식 안의 코드는 Typst에서처럼 실행됩니다. `#let`, 함수, `if`, 반복문, `set`·`show` 규칙, 배열, 사전, `calc`, `numbering`, `type`을 쓸 수 있습니다.

가볍게 유지하려고 두 기능은 기본으로 꺼 두었습니다. 정규식(문자열 메서드와 show 규칙)의 `regex`와 자리 채우기 글의 `lorem`입니다. 쓰려면 의존성에 `features = ["regex", "lorem"]`를 더합니다.

## 공통 정의

모든 수식 앞에 둘 내용은 머리말에 씁니다. Typst 문서의 첫 부분처럼 쓰므로 별도 파일로 둘 수 있습니다.

```typ
#set math.mat(delim: "[")
#let ket(x) = $lr(| #x chevron.r)$
```

```rust
use typml::{Config, Converter, MathDisplay};

let converter = Converter::new(Config {
    preamble: include_str!("math.typ").into(),
    ..Config::default()
})?;
let mathml = converter.to_mathml("mat(1, 2) ket(psi)", MathDisplay::Inline)?;
```

`Config`에 `root`(Typst 프로젝트의 루트처럼 경로의 기준이 되는 디렉터리)를 주면 `#import`와 `#include`로 파일을 읽습니다. 가져온 파일이 다른 파일을 또 가져와도 됩니다. `root`가 없으면 typml은 파일을 읽지 않습니다.

`#import "@preview/physica:0.9.8"`는 `packages`에 준 폴더에서 패키지를 읽습니다. 폴더 구조는 Typst와 같습니다. typml은 아무것도 내려받지 않지만, Typst 컴파일러가 패키지를 받아 두는 폴더를 그대로 쓸 수 있습니다.

## 확장

Typst의 MathML 출력은 아직 새 기능이라 빠진 것이 있습니다. `Config`에 `extensions: true`를 주면 typml이 그 부분을 직접 씁니다. 기본값은 꺼짐이고, 그때 출력은 Typst와 완전히 같습니다.

| 수식 | Typst | 확장을 켜면 |
| --- | --- | --- |
| `overline`, `underline`, `cancel` | 선 없이 본체만 ([#8509](https://github.com/typst/typst/issues/8509)) | 선을 그림 |
| `frac(a, b, style: "skewed")` | 분자만 ([#8701](https://github.com/typst/typst/issues/8701)) | 빗금 양쪽에 분자와 분모 |
| 행렬의 `augment`, `gap` | 무시 ([#8253](https://github.com/typst/typst/issues/8253), [#8260](https://github.com/typst/typst/issues/8260)) | 선과 간격 |
| `*굵게*`, `_강조_`, 코드 글꼴, 링크, `#(1, 2)`, 따옴표 | 브라우저에서 수식을 끊는 HTML ([#8697](https://github.com/typst/typst/issues/8697)). typml은 오류를 냄 | HTML이 허용되는 `<mtext>` 안에 씀 |
| `set math.equation(numbering: "(1)")` | 번호 없음 ([#8117](https://github.com/typst/typst/issues/8117)) | 줄 끝에 번호 |

번호를 매기려면 어느 수식이 다음인지 알아야 합니다. `Converter::convert_numbered`에 문서마다 `EquationCounter`를 넘기면, 확장을 켜든 끄든 번호를 `Output::number`로도 돌려줍니다.

## 명령줄

```sh
cargo install typml
typml --block 'sum_(i=1)^n i = (n(n+1))/2'
```

`--extensions`, `--preamble 파일`, `--root 디렉터리`, `--packages 디렉터리`는 `Config`의 설정과 같습니다. 준 폴더 다음에 Typst의 패키지 폴더도 찾습니다. 한 번 실행에서 받은 수식들은 순서대로 번호가 매겨집니다. `--batch`는 한 프로세스로 수식 여러 개를 바꿉니다. 입력 한 줄은 JSON 문자열 또는 `{"source": "...", "block": true}`이고, 출력 한 줄은 `{"mathml": "...", "warnings": [...]}`(번호가 있으면 `"number"` 포함) 또는 `{"error": "..."}`입니다. 두 선택 기능은 `cargo install typml --features regex,lorem`으로 설치합니다.

## JavaScript

[릴리스](https://github.com/1eedaegon/typml/releases)마다 라이브러리를 WebAssembly로 빌드한 npm 패키지 `typml-js.tgz`가 있습니다.

```sh
npm install https://github.com/1eedaegon/typml/releases/latest/download/typml-js.tgz
```

```js
import { load } from "typml";

const typml = await load();
typml.toMathml("a^2 + b^2 = c^2", { block: true });
```

`typml.configure({ preamble, extensions })`와 `typml.css`가 `Config`와 스타일시트입니다. 브라우저에는 파일이 없으므로 `root`는 없습니다.

## Typst 플러그인

릴리스에는 같은 WebAssembly를 쓰는 Typst 패키지 `typml-typst.tar.gz`도 있습니다. Typst는 자기 수식을 이미 MathML로 씁니다. 이 플러그인은 typml의 MathML을 문서 안에서 문자열로 받아, 비교하거나 `typst eval`로 내보내는 용도입니다.

```typ
#import "typml.typ": to-mathml

#to-mathml("a^2 + b^2 = c^2", block: true, extensions: true)
```

## 안 되는 것

내용을 들여다보는 코드(`.func()`, `.fields()`, `.body`), 상태(`state`, `counter`), 데이터 읽기(`json`, `csv`), 레이아웃(`measure`), WebAssembly 플러그인은 지원하지 않습니다. 레이블과 참조는 문서 전체가 있어야 합니다. `box`나 `heading` 같은 블록은 수식 안에 넣을 수 없습니다. 모두 오류를 돌려줍니다.

어떤 패키지가 되는지도 여기서 갈립니다. Typst Universe의 수식 관련 패키지 26개 중 physica와 xarrow를 포함한 10개를 불러올 수 있습니다. physica 설명서의 수식 35개 중 20개는 Typst와 같은 MathML을 내고 15개는 오류를 냅니다.

변환에는 한도가 있습니다. 수식이 너무 길거나(256 KiB), 너무 깊게 중첩되거나(512단계), 코드가 너무 오래 돌면 오류를 돌려줍니다.

## 확인 방법

`scripts/oracle.sh`가 수식 7,641개를 Typst 0.15.1로 컴파일하고, 테스트는 typml이 같은 바이트를 쓰는지 봅니다. CI는 컴파일러를 다시 돌려 저장된 출력이 맞는지 확인합니다. Typst가 거부하는 382개는 여기서도 오류여야 합니다. 파일이나 패키지를 가져오는 수식, `regex`·`lorem` 기능이 필요한 수식도 같은 방식으로 대조합니다. 대조 수식에는 Typst의 모든 기호와 그 변형, 모든 수식 함수와 그 인자가 들어 있습니다. JavaScript 모듈과 Typst 플러그인도 기본 대조 수식을 모두 돌립니다.

확장은 수식 번호를 포함해 비교할 Typst 출력이 없습니다. Chrome과 WebKit(Safari의 엔진)에서 눈으로 확인했고, 테스트가 그 출력을 고정합니다. Firefox는 확인하지 못했습니다.

## 라이선스

Apache-2.0. 일부는 [Typst](https://github.com/typst/typst)에서 옮겼습니다([NOTICE](NOTICE)).
