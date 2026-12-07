# typml

Typst 컴파일러 없이 Typst 수식을 MathML로 바꾸는 Rust 라이브러리입니다.

[English](README.md)

## 만든 이유

Rust에서 Typst의 MathML을 얻는 다른 방법은 Typst 컴파일러뿐이고, 그러면 프로그램이 20 MB 커집니다. typml은 같은 MathML을 0.73 MB로 냅니다. 정적 사이트 생성기가 빌드할 때 수식을 바꿔 두면 페이지에는 스크립트가 필요 없습니다.

## 사용법

`cargo add typml`로 추가합니다.

```rust
use typml::MathDisplay;

let mathml = typml::to_mathml("sum_(i=1)^n i = (n(n+1))/2", MathDisplay::Block)?;
let page = format!("<style>{}</style>{mathml}", typml::CSS);
```

`Block`은 `$ x $`, `Inline`은 `$x$`입니다. `typml::CSS`는 행렬과 여러 줄 수식을 정렬하며, 페이지에 한 번만 넣습니다.

| 하려는 것 | 방법 |
| --- | --- |
| 모든 수식 앞에 `#set`, `#show`, `#let` 두기 | `Converter::new(Config { preamble, .. })` |
| 파일 가져오기 | `Config`의 `root` |
| `@preview/physica:0.9.8` 같은 패키지 가져오기 | `Config`의 `packages`: 폴더만 읽고 내려받지 않음 |
| Typst MathML이 빼는 것 그리기: `overline`, `cancel`, 행렬 선, 수식 번호 | `extensions: true` |
| 정규식, 자리 채우기 글 | `regex`, `lorem` 기능 (기본으로 꺼짐) |
| 터미널에서 변환 | `cargo install typml` 후 `typml --block 'x^2'` |
| JavaScript나 Typst에서 변환 | [릴리스](https://github.com/1eedaegon/typml/releases)의 `typml-js.tgz`, `typml-typst.tar.gz` |

## 성능

| | typml | Typst 컴파일러 |
| --- | --- | --- |
| 프로그램에 더해지는 크기 | 0.73 MB | 20.10 MB |
| 처음부터 빌드 | 20초 | 242초 |
| 수식당 시간 | 44 µs | 188 µs |
| 최대 메모리 | 4.5 MB | 31.4 MB |
| `typst compile`과 같은 MathML | 7,641개 중 7,641개 | 기준 |

aarch64-apple-darwin, rustc 1.99.1, `opt-level = "s"`, LTO, 5회 중앙값.

## 지원하지 않는 것

내용을 들여다보는 코드(`.func()`, `.fields()`), 상태, 데이터 읽기, 레이아웃, 그리고 이것이 필요한 패키지. 레이블과 참조. 모두 오류를 돌려줍니다.

## 라이선스

Apache-2.0. 일부는 [Typst](https://github.com/typst/typst)에서 옮겼습니다([NOTICE](NOTICE)).
