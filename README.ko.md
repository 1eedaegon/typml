# typml

Typst 컴파일러 없이 Typst 수식을 MathML Core로 바꾸는 Rust 라이브러리입니다. `typst compile --format html`이 쓰는 `<math>` 요소와 같은 결과를 냅니다.

[설치와 사용법](README.md#install) · [검증 범위](README.md#verification)

- **설치** — `Cargo.toml`에 `typml = "0.1.0"`을 넣습니다. Rust 1.92 이상이 필요합니다.
- **변환** — `typml::to_mathml("a^2 + b^2 = c^2", MathDisplay::Block)`. 달러 기호 없이 소스를 넘기고, 블록 수식(`Block`)인지 문장 안 수식(`Inline`)인지 정합니다. 경고도 받으려면 `typml::convert`를 씁니다. [Convert](README.md#convert)
- **스타일시트** — 여러 줄 수식과 행렬의 정렬은 클래스로 표현됩니다. `typml::CSS`(1.5 KB)를 페이지에 한 번 넣습니다. [Stylesheet](README.md#stylesheet)
- **문서 전체 설정** — `Converter::new(Config { preamble })`에 Typst 머리말을 넣으면 `#set`, `#show`, `#let`이 모든 수식에 적용됩니다. [Preamble](README.md#preamble)
- **코드** — 수식 안의 `#` 코드를 평가합니다. 변수, 연산, `if`·`for`·`while`, 함수, 배열·사전, `calc`·`math`·`sym` 모듈을 지원합니다. [Code](README.md#code)
- **한계** — 소스 256 KiB, 중첩 512단계, 평가 10만 회, 호출 깊이 64를 넘으면 오류입니다. 어떤 입력에도 패닉하지 않습니다. [Limits](README.md#limits)
- **변환하지 않는 것** — Typst가 수식 안에 HTML 요소를 쓰는 경우(굵은 글씨, 링크, 배열을 그대로 출력 등)와 `lorem`, `numbering`, `regex`, `import`는 오류입니다. Typst와 다른 출력은 내지 않습니다. [Not converted](README.md#not-converted)
- **검증** — 수식 2,476개의 출력이 Typst 0.15.1과 바이트 단위로 같고, Typst가 거부하는 166개는 여기서도 거부합니다. Chrome 외의 브라우저, 다른 Typst 버전, WebAssembly, Windows는 확인하지 않았습니다.
- **라이선스** — Apache-2.0. 일부는 [Typst](https://github.com/typst/typst)에서 옮겼습니다([NOTICE](NOTICE)).
