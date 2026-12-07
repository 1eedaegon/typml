//! typml as a Typst plugin, for `plugin("typml.wasm")`. `typml.typ` calls it.
//!
//! Typst passes the arguments as bytes and gets bytes back, through the two
//! functions it provides to every plugin. A function returns 0 when what it
//! sent back is the result and 1 when it is an error message.

use typml::{Config, Converter, MathDisplay};

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "typst_env")]
unsafe extern "C" {
    fn wasm_minimal_protocol_send_result_to_host(ptr: *const u8, len: usize);
    fn wasm_minimal_protocol_write_args_to_buffer(ptr: *mut u8);
}

/// The arguments of the call, each as text.
#[cfg(target_arch = "wasm32")]
fn arguments(lens: &[usize]) -> Vec<String> {
    let mut buffer = vec![0u8; lens.iter().sum()];
    unsafe { wasm_minimal_protocol_write_args_to_buffer(buffer.as_mut_ptr()) };
    let mut rest = buffer.as_slice();
    lens.iter()
        .map(|&len| {
            let (argument, after) = rest.split_at(len);
            rest = after;
            String::from_utf8_lossy(argument).into_owned()
        })
        .collect()
}

#[cfg(target_arch = "wasm32")]
fn send(result: Result<String, String>) -> i32 {
    let (text, status) = match result {
        Ok(text) => (text, 0),
        Err(text) => (text, 1),
    };
    unsafe { wasm_minimal_protocol_send_result_to_host(text.as_ptr(), text.len()) };
    status
}

/// Converts an equation with a preamble. `flags` holds `block` and
/// `extensions`, separated by commas.
fn convert(source: &str, preamble: &str, flags: &str) -> Result<String, String> {
    let flags: Vec<&str> = flags.split(',').filter(|flag| !flag.is_empty()).collect();
    if let Some(unknown) = flags
        .iter()
        .find(|flag| !matches!(**flag, "block" | "extensions"))
    {
        return Err(format!("unknown flag \"{unknown}\""));
    }
    let config = Config {
        preamble: preamble.into(),
        extensions: flags.contains(&"extensions"),
        ..Config::default()
    };
    let display = if flags.contains(&"block") {
        MathDisplay::Block
    } else {
        MathDisplay::Inline
    };
    Converter::new(config)
        .and_then(|converter| converter.to_mathml(source, display))
        .map_err(|error| error.to_string())
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn to_mathml(source_len: usize, preamble_len: usize, flags_len: usize) -> i32 {
    let arguments = arguments(&[source_len, preamble_len, flags_len]);
    send(convert(&arguments[0], &arguments[1], &arguments[2]))
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn css() -> i32 {
    send(Ok(typml::CSS.into()))
}

#[cfg(test)]
mod tests {
    use super::convert;

    #[test]
    fn flags_choose_the_display_and_the_extensions() {
        assert_eq!(convert("x", "", "").unwrap(), "<math><mi>𝑥</mi></math>");
        assert!(
            convert("x", "", "block")
                .unwrap()
                .contains("display=\"block\"")
        );
        assert!(
            convert("overline(x)", "", "block,extensions")
                .unwrap()
                .contains("border-top")
        );
        assert_eq!(
            convert("x", "", "bold").unwrap_err(),
            "unknown flag \"bold\""
        );
        assert!(
            convert("RR", "#let RR = 1", "")
                .unwrap()
                .contains("<mn>1</mn>")
        );
    }
}
