use tero_abi::InternalError;

#[cfg(target_arch = "wasm32")]
mod imports {
    #[link(wasm_import_module = "tero_host")]
    unsafe extern "C" {
        pub fn internal_error(code: i32);
    }
}

#[cfg(target_arch = "wasm32")]
pub fn internal_error(error: InternalError) {
    unsafe { imports::internal_error(error as i32) }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn internal_error(error: InternalError) {
    let _ = error;
}
