//! typml as a WebAssembly module with no imports. `typml.js` calls it.
//!
//! The host writes text into memory it got from `alloc`, then calls a
//! function. Each function leaves its answer in a buffer that `result_ptr`
//! and `result_len` point to, and returns 0 when the answer is the result or
//! 1 when it is an error message.

use std::cell::RefCell;

use typml::{Config, Converter, MathDisplay};

thread_local! {
    static CONVERTER: RefCell<Converter> = RefCell::new(Converter::default());
    static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

const OK: u32 = 0;
const ERROR: u32 = 1;

/// Memory of `len` bytes for the host to write into. The function it is
/// passed to takes it back.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

#[unsafe(no_mangle)]
pub extern "C" fn result_ptr() -> *const u8 {
    RESULT.with(|result| result.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn result_len() -> usize {
    RESULT.with(|result| result.borrow().len())
}

/// Takes back text that the host wrote into memory from `alloc`.
///
/// # Safety
/// `ptr` comes from `alloc(len)` and holds `len` bytes.
unsafe fn take(ptr: *mut u8, len: usize) -> String {
    let bytes = unsafe { Vec::from_raw_parts(ptr, len, len.max(1)) };
    String::from_utf8_lossy(&bytes).into_owned()
}

fn answer(text: &str, status: u32) -> u32 {
    RESULT.with(|result| *result.borrow_mut() = text.as_bytes().to_vec());
    status
}

/// Sets the preamble and the extensions for the conversions that follow.
///
/// # Safety
/// `ptr` comes from `alloc(len)` and holds `len` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn configure(ptr: *mut u8, len: usize, extensions: u32) -> u32 {
    let preamble = unsafe { take(ptr, len) };
    let config = Config {
        preamble,
        extensions: extensions == 1,
        ..Config::default()
    };
    match Converter::new(config) {
        Ok(converter) => {
            CONVERTER.with(|current| *current.borrow_mut() = converter);
            answer("", OK)
        }
        Err(error) => answer(&error.to_string(), ERROR),
    }
}

/// Converts an equation. The result is the MathML, followed by each warning
/// after a NUL byte.
///
/// # Safety
/// `ptr` comes from `alloc(len)` and holds `len` bytes of UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn convert(ptr: *mut u8, len: usize, block: u32) -> u32 {
    let source = unsafe { take(ptr, len) };
    let display = if block == 1 {
        MathDisplay::Block
    } else {
        MathDisplay::Inline
    };
    let converted = CONVERTER.with(|converter| converter.borrow().convert(&source, display));
    match converted {
        Ok(output) => {
            let mut text = output.mathml;
            for warning in output.warnings {
                text.push('\0');
                text.push_str(&warning);
            }
            answer(&text, OK)
        }
        Err(error) => answer(&error.to_string(), ERROR),
    }
}

/// The stylesheet that MathML from typml needs.
#[unsafe(no_mangle)]
pub extern "C" fn css() -> u32 {
    answer(typml::CSS, OK)
}
