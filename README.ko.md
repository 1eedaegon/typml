# typml

- **무엇인가**: Typst 컴파일러 없이 Typst 수식을 MathML Core로 바꾸는 Rust 라이브러리입니다. `typst compile --format html`이 쓰는 `<math>` 요소와 같은 결과를 냅니다.
- **쓰는 법**: `typml::to_mathml("a^2 + b^2 = c^2", MathDisplay::Block)`. 달러 기호 없이 수식 소스를 넘기고, 두 번째 인자로 블록 수식(`Block`)인지 문장 안 수식(`Inline`)인지 정합니다. 경고까지 받으려면 `typml::convert`를 씁니다.
- **스타일시트**: 여러 줄 수식과 행렬의 정렬은 클래스로 표현됩니다. `typml::CSS`(1.5 KB)를 페이지에 한 번 넣으세요.
- **문서 전체 기본값**: `Converter::new(Config { preamble })`에 Typst 머리말을 그대로 넣습니다. `#set math.mat(delim: "[")` 같은 `set` 규칙과 `#let` 정의가 모든 수식에 적용됩니다.
- **코드**: 수식 안의 `#` 코드를 평가합니다. 변수, 연산, `if`·`for`·`while`, 함수 정의, 배열·사전, 내용 블록, `calc`·`math`·`sym` 모듈이 됩니다.
- **한계**: 소스 256 KiB, 중첩 512단계, 평가 10만 회, 호출 깊이 64를 넘으면 오류입니다. 입력 때문에 패닉하지 않습니다.
- **변환하지 않는 것**: Typst가 수식 안에 HTML을 쓰는 경우(굵은 글씨, 링크, 배열을 그대로 출력 등)와 `show`·`import`는 오류를 냅니다. 다른 출력을 내지는 않습니다.
- **검증**: 수식 2,278개의 출력이 Typst 0.15.1과 바이트 단위로 같습니다. Typst가 거부하는 122개는 여기서도 거부합니다. 브라우저 렌더링, 다른 Typst 버전, WebAssembly, macOS 이외의 운영체제는 확인하지 않았습니다.
- **라이선스**: Apache-2.0. 일부는 [Typst](https://github.com/typst/typst)에서 옮겼습니다([NOTICE](NOTICE)).

자세한 내용은 [README.md](README.md)에 있습니다.
