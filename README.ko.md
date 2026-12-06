# typml

Typst 수식을 MathML로 바꾸는 Rust 라이브러리입니다. Typst 컴파일러가 들어 있지 않아서, 정적 사이트 생성기가 빌드할 때 `$x^2$`를 `<math>` 요소로 바꾸는 용도로 가볍게 쓸 수 있습니다. 페이지에는 스크립트가 필요 없습니다.

출력은 `typst compile --format html`이 같은 수식에 대해 쓰는 것과 같습니다. Typst 컴파일러를 넣으면 프로그램이 수십 MB 커지고, typml은 약 0.65 MB 커집니다.

[English](README.md)

## 사용

`cargo add typml`로 추가합니다.

```rust
use typml::MathDisplay;

let mathml = typml::to_mathml("x = (-b plus.minus sqrt(b^2 - 4 a c)) / (2 a)", MathDisplay::Block)?;
let page = format!("<style>{}</style>{mathml}", typml::CSS);
```

수식은 달러 기호 없이 넘깁니다. `Block`은 `$ x $`, `Inline`은 `$x$`입니다. `typml::CSS`는 행렬과 여러 줄 수식을 정렬하는 1.5 KB 스타일시트로, 페이지에 한 번만 넣으면 됩니다.

수식 안의 코드는 Typst에서처럼 실행됩니다. `#let`, 함수, `if`, 반복문, `set`·`show` 규칙, 배열, 사전, `calc`를 쓸 수 있습니다.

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

## 확장

Typst의 MathML 출력은 아직 새 기능이라 빠진 것이 있습니다. `Config`에 `extensions: true`를 주면 typml이 그 부분을 직접 씁니다. 기본값은 꺼짐이고, 그때 출력은 Typst와 완전히 같습니다.

| 수식 | Typst | 확장을 켜면 |
| --- | --- | --- |
| `overline`, `underline`, `cancel` | 선 없이 본체만 ([#8509](https://github.com/typst/typst/issues/8509)) | 선을 그림 |
| `frac(a, b, style: "skewed")` | 분자만 ([#8701](https://github.com/typst/typst/issues/8701)) | 빗금 양쪽에 분자와 분모 |
| 행렬의 `augment`, `gap` | 무시 ([#8253](https://github.com/typst/typst/issues/8253), [#8260](https://github.com/typst/typst/issues/8260)) | 선과 간격 |
| `*굵게*`, `_강조_`, 코드 글꼴, 링크, `#(1, 2)`, 따옴표 | 브라우저에서 수식을 끊는 HTML ([#8697](https://github.com/typst/typst/issues/8697)). typml은 오류를 냄 | HTML이 허용되는 `<mtext>` 안에 씀 |

## 안 되는 것

`lorem`, `numbering`, `regex`, 패키지(`@preview/..`)는 구현하지 않았습니다. 레이블, 카운터, 수식 번호는 문서 전체가 있어야 합니다. `box`나 `heading` 같은 블록은 수식 안에 넣을 수 없습니다. 모두 오류를 돌려줍니다.

변환에는 한도가 있습니다. 수식이 너무 길거나(256 KiB), 너무 깊게 중첩되거나(512단계), 코드가 너무 오래 돌면 오류를 돌려줍니다.

## 확인 방법

`scripts/oracle.sh`가 수식 7,365개를 Typst 0.15.1로 컴파일하고, 테스트는 typml이 같은 바이트를 쓰는지 봅니다. CI는 컴파일러를 다시 돌려 저장된 출력이 맞는지 확인합니다. Typst가 거부하는 375개는 여기서도 오류여야 합니다. 파일을 가져오는 수식도 같은 방식으로 대조합니다. 대조 수식에는 Typst의 모든 기호와 그 변형, 모든 수식 함수와 그 인자가 들어 있습니다.

확장은 비교할 Typst 출력이 없습니다. Chrome과 WebKit(Safari의 엔진)에서 눈으로 확인했고, 테스트가 그 출력을 고정합니다. Firefox는 확인하지 못했습니다.

## 라이선스

Apache-2.0. 일부는 [Typst](https://github.com/typst/typst)에서 옮겼습니다([NOTICE](NOTICE)).
