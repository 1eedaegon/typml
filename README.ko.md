# typml

Typst 수식을 MathML로 바꾸는 Rust 라이브러리입니다. Typst 컴파일러의 라이브러리 의존성을 걷어 내고 가볍게 다시 썼습니다. 컴파일러 크레이트 중 남긴 것은 파서와 작은 데이터 크레이트(기호, MathML 표)뿐이고, 평가, show 규칙, MathML 출력은 새로 썼습니다. 나오는 MathML은 `typst compile`과 같습니다.

[English](README.md) · [플레이그라운드](https://1eedaegon.github.io/typml/): 브라우저에서 변환

## 만든 이유

Rust에서 Typst의 MathML을 얻는 다른 방법은 Typst 컴파일러뿐이고, 그러면 프로그램이 20 MB 커집니다. typml은 같은 MathML을 0.83 MB로 냅니다. 정적 사이트 생성기가 빌드할 때 수식을 바꿔 두면 페이지에는 스크립트가 필요 없습니다.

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
| 파일 가져오기, `json`·`csv`·텍스트 파일 읽기 | `Config`의 `root` |
| `@preview/physica:0.9.8` 같은 패키지 가져오기 | `Config`의 `packages`: 폴더만 읽고 내려받지 않음 |
| Typst에 함수가 없는 MathML Core 쓰기: `ms`, `maction`, `mstyle`, 셀 병합 | Typst처럼 `#html.elem("ms")[x]` |
| Typst MathML이 빼는 것 그리기: `overline`, `cancel`, `hide`, `box`, `pad`, `move`, 글자 색, 행렬 선, 수식 번호 | `extensions: true` |
| 한 페이지의 수식에 번호를 매기고 `state`를 다음 수식으로 넘기기 | 페이지마다 `Document` 하나로 `converter.convert_in(source, display, &mut document)` |
| 정규식, 자리 채우기 글 | `regex`, `lorem` 기능 (기본으로 꺼짐) |
| JavaScript나 Typst에서 변환 | [릴리스](https://github.com/1eedaegon/typml/releases)의 `typml-js.tgz`, `typml-typst.tar.gz` |

## 명령줄

```sh
cargo install typml
typml 'a^2 + b^2 = c^2'               # 문장 안, $x$
typml --block 'sum_(i=1)^n i'         # 블록, $ x $
echo 'x^2' | typml                    # 표준 입력에서
typml --batch < equations.jsonl       # 수식마다 JSON 한 줄 입력, 한 줄 출력
```

나머지 옵션 `--extensions`, `--preamble`, `--root`, `--packages`, `--css`는 `typml --help`에 있습니다.

## 성능

| | typml | Typst 컴파일러 |
| --- | --- | --- |
| 프로그램에 더해지는 크기 | 0.83 MB | 20.10 MB |
| 처음부터 빌드 | 18초 | 242초 |
| 수식당 시간 | 41 µs | 188 µs |
| 최대 메모리 | 4.5 MB | 31.4 MB |
| `typst compile`과 같은 MathML | 8,014개 중 8,014개 | 기준 |

aarch64-apple-darwin, rustc 1.99.1, `opt-level = "s"`, LTO, 5회 중앙값.

## 지원하지 않는 것

내용을 배치하거나 크기를 재는 코드, 카운터, `state.final()`처럼 문서 전체를 묻는 코드, WebAssembly 플러그인, 그리고 이것이 필요한 패키지. 레이블과 참조. 모두 오류를 돌려줍니다.

## 라이선스

Apache-2.0. 일부는 [Typst](https://github.com/typst/typst)에서 옮겼습니다([NOTICE](NOTICE)).
