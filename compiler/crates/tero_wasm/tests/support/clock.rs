use tero_base::{BuildMode, Roots, VirtualProject};
use tero_core::HandlerKind;
use tero_driver::{Stop, compile_rooted};
use tero_library::HostCapability;

const HANDLER: &str = r#"
handler fixture_clock() -> Clock {
    instant() { return @1970-01-01T00:00Z; }
    zoned_date_time(zone) { return Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone); }
    date_time(zone) { return ZonedDateTime.to_date_time(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }
    date(zone) { return ZonedDateTime.to_date(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }
    time(zone) { return ZonedDateTime.to_time(Instant.to_zoned_date_time(@1970-01-01T00:00Z, zone)); }
    wait(duration) { let _ = duration; }
}
"#;

pub fn fixture(source: &str) -> Vec<u8> {
    emit_with_clock(source, Roots::Entry, |_| {})
}

pub fn emit_with_clock(
    source: &str,
    roots: Roots,
    bind: impl FnOnce(&mut tero_core::Program),
) -> Vec<u8> {
    let project = VirtualProject::new()
        .with_file(
            "project.tero",
            include_str!("../../../../programs/hello/project.tero"),
        )
        .with_file(
            "app/mod.tero",
            include_str!("../../../../programs/hello/app/mod.tero"),
        )
        .with_file("app/main.tero", &format!("{source}\n{HANDLER}"));
    let built = compile_rooted(&project, BuildMode::Program, Stop::AfterLower, roots);
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    let mut core = built.core.unwrap();
    let clock = core
        .handlers
        .iter_mut()
        .find(|handler| {
            handler.name == "fixture_clock"
                && core.capabilities[handler.capability.0 as usize].host
                    == Some(HostCapability::Clock)
        })
        .unwrap();
    clock.kind = HandlerKind::Host(HostCapability::Clock);
    bind(&mut core);
    tero_core::validate(&core).unwrap();
    tero_wasm::emit(&core, &built.sources).unwrap()
}
