mod support;

use support::*;
use tero_core::{
    Expr, Function, FunctionKind, GrowOp, Operand, Program, Stmt, TypeDef, TypeId, TypeKind,
};

const INTS: TypeId = TypeId(6);
const INSTALLED: tero_core::EvidenceRef = tero_core::EvidenceRef::Installed(tero_core::RegionId(0));

fn address_probe() -> Function {
    let mut function = function(
        declared(
            "probe_storage_address",
            &[("value", INTS)],
            &[],
            0,
            INT,
            None,
        ),
        block(vec![], tero_core::BlockEnd::Unreachable(main_span())),
    );
    function.kind = FunctionKind::Declared;
    function.instance.type_args = vec![INTS];
    function
}

struct Main {
    locals: Vec<(String, TypeId)>,
    statements: Vec<Stmt>,
}

impl Main {
    fn bind(&mut self, ty: TypeId, value: Expr) -> Operand {
        self.locals.push((format!("v{}", self.locals.len()), ty));
        let index = self.locals.len() as u32;
        self.statements.push(let_(index, value));
        local(index)
    }

    fn grow(&mut self, base: &Operand, item: i64, consumes: bool) -> Operand {
        self.bind(
            INTS,
            Expr::Grow {
                op: GrowOp::Append,
                ty: INTS,
                base: base.clone(),
                args: vec![int(item)],
                consumes,
            },
        )
    }

    fn address(&mut self, array: &Operand) -> Operand {
        self.bind(INT, Expr::Call(call(1, vec![array.clone()], vec![], INT)))
    }
}

fn run_addresses(build: impl FnOnce(&mut Main) -> Vec<Operand>, name: &str) -> Vec<i64> {
    let mut main = Main {
        locals: Vec::new(),
        statements: Vec::new(),
    };
    let addresses = build(&mut main);
    let parts: Vec<_> = addresses
        .iter()
        .flat_map(|address| [int_part(address.clone()), text(" ")])
        .collect();
    let line = main.bind(STRING, Expr::Interpolate { parts });
    main.statements.push(print(INSTALLED, line));
    let locals: Vec<(&str, TypeId)> = main
        .locals
        .iter()
        .map(|(name, ty)| (name.as_str(), *ty))
        .collect();
    let entry = console_main(&locals, main.statements, exit_success());
    let mut built: Program = program(Vec::new(), 0);
    built.types.push(TypeDef {
        name: "Array".to_string(),
        kind: TypeKind::Array(INT),
    });
    built.functions = vec![entry, address_probe()];
    built.finalize();
    let bytes = emit_valid(&built);
    let events = run_everywhere(name, &bytes, &Host::Web);
    let (written, rest) = printed(&events);
    assert_eq!(rest, [exit_line(0)], "{name}");
    written
        .split_whitespace()
        .map(|number| number.parse().expect("an address"))
        .collect()
}

fn spare_array(main: &mut Main) -> Operand {
    let empty = main.bind(
        INTS,
        Expr::Array {
            ty: INTS,
            items: Vec::new(),
        },
    );
    let one = main.grow(&empty, 1, true);
    main.grow(&one, 2, true)
}

#[test]
fn grows_that_do_not_consume_never_view_the_storage_of_their_base() {
    let addresses = run_addresses(
        |main| {
            let base = spare_array(main);
            let first = main.grow(&base, 3, false);
            let second = main.grow(&base, 4, false);
            vec![
                main.address(&base),
                main.address(&first),
                main.address(&second),
            ]
        },
        "storage-disjoint",
    );
    let [base, first, second] = addresses[..] else {
        panic!("three addresses");
    };
    assert_ne!(base, first);
    assert_ne!(base, second);
    assert_ne!(first, second);
}

#[test]
fn a_grow_that_consumes_keeps_using_the_storage_of_its_base() {
    let single = run_addresses(
        |main| {
            let empty = main.bind(
                INTS,
                Expr::Array {
                    ty: INTS,
                    items: Vec::new(),
                },
            );
            let one = main.grow(&empty, 1, true);
            vec![main.address(&one)]
        },
        "storage-single",
    );
    let chained = run_addresses(
        |main| {
            let base = spare_array(main);
            let grown = main.grow(&base, 3, true);
            vec![main.address(&grown)]
        },
        "storage-consumed",
    );
    assert_eq!(single, chained);
}
