use tero_base::VirtualProject;

use crate::wire::{OutputKind, decode_project};
use crate::{CompileOutput, compile_project};

#[repr(C)]
struct OutputRecord {
    kind: u32,
    data: *mut u8,
    len: usize,
    capacity: usize,
}

fn compile_bytes(input: &[u8]) -> (OutputKind, Vec<u8>) {
    let project: VirtualProject = match decode_project(input) {
        Ok(project) => project,
        Err(error) => {
            return (
                OutputKind::BadInput,
                format!("the compiler could not read the project: {error:?}").into_bytes(),
            );
        }
    };
    match compile_project(&project) {
        CompileOutput::Module(bytes) => (OutputKind::Module, bytes),
        CompileOutput::Diagnostics(json) => (OutputKind::Diagnostics, json.into_bytes()),
    }
}

#[unsafe(no_mangle)]
extern "C" fn tero_alloc(len: usize) -> *mut u8 {
    let mut buffer = std::mem::ManuallyDrop::new(Vec::<u8>::with_capacity(len));
    buffer.as_mut_ptr()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tero_free(address: *mut u8, capacity: usize) {
    drop(unsafe { Vec::from_raw_parts(address, 0, capacity) });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tero_compile(input: *const u8, len: usize) -> *mut OutputRecord {
    let bytes = unsafe { std::slice::from_raw_parts(input, len) };
    let (kind, data) = compile_bytes(bytes);
    let mut data = std::mem::ManuallyDrop::new(data);
    Box::into_raw(Box::new(OutputRecord {
        kind: kind as u32,
        data: data.as_mut_ptr(),
        len: data.len(),
        capacity: data.capacity(),
    }))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn tero_output_free(record: *mut OutputRecord) {
    let record = unsafe { Box::from_raw(record) };
    drop(unsafe { Vec::from_raw_parts(record.data, record.len, record.capacity) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::encode_project;

    #[test]
    fn the_exports_round_trip_a_compile() {
        let input = encode_project(&VirtualProject::new());
        unsafe {
            let address = tero_alloc(input.len());
            std::ptr::copy_nonoverlapping(input.as_ptr(), address, input.len());
            let record = tero_compile(address, input.len());
            tero_free(address, input.len());
            assert_eq!((*record).kind, OutputKind::Diagnostics as u32);
            tero_output_free(record);
        }
    }

    #[test]
    fn bad_input_is_reported() {
        let (kind, message) = compile_bytes(&[1, 0]);
        assert_eq!(kind, OutputKind::BadInput);
        assert!(String::from_utf8_lossy(&message).contains("Truncated"));
    }
}
