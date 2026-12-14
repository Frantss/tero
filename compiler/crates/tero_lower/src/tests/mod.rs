mod closures;
mod data;
mod failures;
mod handlers;
mod matching;
mod stage1;
mod suspension;
mod tail;

use tero_types::{Binding, Constructor, Decision, DecisionPlan, Place, Projection, Test};

use crate::fixture::{Fixture, build};

pub const HOST: &str = "from \"@tero/host\" import { Console, native_console };\n";

pub fn fixture(source: &str) -> Fixture {
    build(&[("app/main.tero", source)])
}

pub fn fixture_with_array(source: &str) -> Fixture {
    crate::fixture::build_with(
        &[("app/main.tero", source)],
        &[("#prelude/array.tero", ARRAY_LIBRARY)],
    )
}

pub const ARRAY_LIBRARY: &str = "fn Array.append<T>(items: Array<T>, item: T) -> Array<T>;
fn Array.concat<T>(items: Array<T>, other: Array<T>) -> Array<T>;
fn Array.empty<T>() -> Array<T>;
fn Array.length<T>(items: Array<T>) -> Int;
";

pub fn lower_fixture(fixture: &Fixture) -> tero_core::Program {
    match fixture.lower() {
        Ok(program) => program,
        Err(error) => panic!("lowering failed: {}", error.message),
    }
}

pub fn lowered(source: &str) -> tero_core::Program {
    lower_fixture(&fixture(source))
}

pub fn assert_core(program: &tero_core::Program, expected: &str) {
    let actual = tero_core::print_program(program);
    assert_eq!(actual, expected, "\nactual:\n{actual}");
    tero_core::validate(program).expect("a valid program");
}

pub fn snapshot(name: &str, program: &tero_core::Program) {
    tero_core::validate(program).expect("a valid program");
    let actual = tero_core::print_program(program);
    let path = format!("{}/snapshots/{name}.core", env!("CARGO_MANIFEST_DIR"));
    if std::env::var("UPDATE_SNAPSHOTS").is_ok() {
        std::fs::create_dir_all(format!("{}/snapshots", env!("CARGO_MANIFEST_DIR"))).unwrap();
        std::fs::write(&path, &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("missing snapshot {path}; run with UPDATE_SNAPSHOTS=1"));
    assert_eq!(
        actual, expected,
        "\nsnapshot {name} differs; actual:\n{actual}"
    );
}

pub fn place(scrutinee: u32, path: Vec<Projection>) -> Place {
    Place { scrutinee, path }
}

pub fn arm(index: u32) -> Decision {
    Decision::Arm {
        arm: index,
        bindings: vec![],
        guarded: false,
        otherwise: None,
    }
}

pub fn arm_with(index: u32, bindings: Vec<Binding>) -> Decision {
    Decision::Arm {
        arm: index,
        bindings,
        guarded: false,
        otherwise: None,
    }
}

pub fn bind(fixture: &Fixture, name: &str, place: Place) -> Binding {
    Binding {
        local: fixture.local_named(name),
        place,
    }
}

pub fn plan(
    fixture: &mut Fixture,
    site: usize,
    scrutinees: &[(&str, &[&str])],
    arms: u32,
    tree: Decision,
) {
    let mut types = Vec::new();
    for (name, args) in scrutinees {
        let mut lowered_args = Vec::new();
        for arg in *args {
            lowered_args.push(fixture.ty_of(arg, &[]));
        }
        types.push(fixture.ty_of(name, &lowered_args));
    }
    fixture.set_plan(
        site,
        DecisionPlan {
            scrutinees: types,
            arms,
            templates: vec![],
            tree,
        },
    );
}

pub fn single_plan(fixture: &mut Fixture, site: usize, scrutinee: &str, arms: u32, tree: Decision) {
    plan(fixture, site, &[(scrutinee, &[])], arms, tree);
}

pub fn switch(
    place: Place,
    cases: Vec<(Constructor, Decision)>,
    default: Option<Decision>,
) -> Decision {
    Decision::Switch {
        place,
        cases,
        default: default.map(Box::new),
    }
}
