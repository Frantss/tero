mod depth;
mod fixtures;
mod harvest;
mod judge;
mod metadata;
mod place;
mod report;
mod run;
mod runtime;
mod scan;

use std::path::{Path, PathBuf};

pub use depth::{Depth, DepthRow, render_depth, wasm_features};
pub use fixtures::{Declaration, Import, declarations, declared_keys, imports, select};
pub use harvest::{
    ChapterHarvest, Example, Expectation, Shape, harvest_chapter, harvest_reference, shape_of,
};
pub use metadata::{Action, Entry, MILESTONES, parse_equivalences, parse_metadata, rule_ids_in};
pub use place::{ExampleRegion, Placed};
pub use report::{ChapterReport, TrackReport, render_report, render_tracks};
pub use run::{CompileFn, ENTRY, ENTRY_PATH, Outcome, PLACEHOLDER, Suite, is_build_file};
pub use scan::{Region, declares_main, region_at, top_level_heads};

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
