fn main() {
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        for argument in [
            "--import-memory",
            "--import-table",
            "--export=__heap_base",
            "--export=__data_end",
        ] {
            println!("cargo:rustc-link-arg-cdylib={argument}");
        }
    }
}
