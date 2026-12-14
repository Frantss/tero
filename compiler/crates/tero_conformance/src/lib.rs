mod fixtures;
mod harvest;
mod metadata;
mod run;

use std::path::{Path, PathBuf};

pub use fixtures::{Declaration, declarations, declared_keys};
pub use harvest::{Example, Expectation, Shape, harvest_chapter, harvest_reference};
pub use metadata::{Action, Entry, parse_equivalences, parse_metadata};
pub use run::{ChapterReport, Outcome, Suite, render_report};

pub fn compiler_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn reference_root() -> PathBuf {
    compiler_root().join("../spec/reference")
}

pub fn conformance_root() -> PathBuf {
    compiler_root().join("conformance")
}

pub fn fnv_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", hash >> 32)
}
