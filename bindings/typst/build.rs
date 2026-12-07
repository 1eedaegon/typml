// WebAssembly has no threads, so typml converts on the module's own stack,
// which has to be `typml::WASM_STACK_SIZE` bytes.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_FAMILY").as_deref() == Ok("wasm") {
        println!("cargo:rustc-link-arg=-zstack-size=33554432");
    }
}
