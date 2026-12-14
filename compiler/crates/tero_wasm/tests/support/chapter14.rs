use super::{sample as clock, support::*};
use tero_base::Roots;
use tero_core::{
    BlockEnd, CapabilityId, EvidenceRef, Expr, FunctionId, FunctionKind, HandlerId, HandlerKind,
    Program,
};
use tero_library::HostCapability;

const REFERENCE: &str = include_str!("../../../../../spec/reference/14-concurrency.md");

const FIXTURES: &str = r#"
effect Serial {}
handler serial() -> Serial {}

fn serial_all(env: Unit, items: Array<QuoteRequest>, limit: Int, run: (QuoteRequest) => QuoteOutcome) -> Array<QuoteOutcome> {
    let _ = env;
    let _ = limit;
    return Array.map(items, run);
}

fails TimedOut
fn serial_within(env: Unit, limit: Duration, run: () => Result<Decimal, SupplierFailure>) -> Result<Decimal, SupplierFailure> {
    let _ = env;
    return match limit == Duration.seconds(2i) {
        true => run(),
        false => fail TimedOut.After { limit },
    };
}

needs Clock, Tasks, Suppliers
fn specialize_suspending_callbacks(request: QuoteRequest) -> Unit {
    let _ = serial_all((), [request], 5i, (item) => quote(item));
    let _ = catch serial_within((), Duration.seconds(2i), () => catch price_of(request));
}

needs Clock, Console
handler prices() -> Suppliers {
    price(product, supplier) {
        Console.print("wait {product.value} {supplier.value}");
        Clock.wait(Duration.milliseconds(1i));
        Console.print("resume");
        return 10.0d;
    }
}

fn success(amount: Decimal) -> Result<Result<Decimal, SupplierFailure>, TimedOut> {
    return Result.Ok { value: Result.Ok { value: amount } };
}

needs Clock, Tasks, Suppliers, Console
fn exercise() -> ExitCode {
    let request = QuoteRequest { product: ProductId { value: "tea" }, supplier: SupplierId { value: "shop" } };
    let first = quote(request);
    let second = catch price_in_time(request);
    let taxed = catch taxed_price(request);
    let group = quote_all([request]);
    let mapped = quoted_requests([request]);
    let expected = success(10.0d);
    let quoted = first.priced == expected;
    let plain = second == expected;
    let total = taxed == success(12.0d);
    let grouped = Array.get(group, 0i) == Option.Some { value: first };
    let extracted = Array.get(mapped, 0i) == Option.Some { value: request };
    Console.print("checked {quoted} {plain} {total} {grouped} {extracted}");
    return ExitCode.Success;
}

fn main() -> ExitCode {
    with native_console();
    with fixture_clock();
    with prices();
    with serial();
    return ExitCode.Success;
}
"#;

fn install_serial_tasks(core: &mut Program) {
    let tasks = core
        .capabilities
        .iter()
        .position(|cap| cap.host == Some(HostCapability::Tasks))
        .unwrap();
    let serial = core
        .handlers
        .iter()
        .position(|h| h.name == "serial")
        .unwrap();
    let handler = &mut core.handlers[serial];
    handler.capability = CapabilityId(tasks as u32);
    let HandlerKind::Defined { operations, .. } = &mut handler.kind else {
        panic!("[tasks.capability.replace]")
    };
    for (slot, sig) in core.capabilities[tasks].operations.iter().enumerate() {
        let name = format!("serial_{}", sig.name);
        let id = core
            .functions
            .iter()
            .position(|f| f.name == name && f.instance.callback_suspends == [true])
            .unwrap();
        let f = &mut core.functions[id];
        assert_eq!(f.result, sig.result);
        assert_eq!(f.fails, sig.fails);
        assert!(
            f.params[1..]
                .iter()
                .map(|p| f.locals[p.0 as usize].ty)
                .eq(sig.params.iter().copied())
        );
        f.kind = FunctionKind::Operation {
            handler: HandlerId(serial as u32),
            slot: slot as u32,
        };
        operations.push(FunctionId(id as u32));
    }
}

fn invoke_rooted_examples(core: &mut Program) {
    install_serial_tasks(core);
    let target = core
        .functions
        .iter()
        .position(|f| f.name == "exercise")
        .unwrap();
    let needed = core.functions[target].evidence.clone();
    let main = &mut core.functions[core.entry.0 as usize];
    main.suspends = true;
    let mut body = &mut main.body;
    let mut installed = std::collections::HashMap::new();
    for _ in &needed {
        let BlockEnd::Yield(expr) = &mut body.end else {
            panic!("expected a handler installation")
        };
        let Expr::With(with) = expr.as_mut() else {
            panic!("expected a handler installation")
        };
        installed.insert(
            core.handlers[with.handler.0 as usize].capability,
            EvidenceRef::Installed(with.region),
        );
        body = &mut with.body;
    }
    let mut invoke = call(
        target as u32,
        vec![],
        needed.iter().map(|c| installed[c]).collect(),
        main.result,
    );
    invoke.suspends = true;
    invoke.span = body.span;
    body.statements.clear();
    body.end = yield_expr(Expr::Call(invoke));
    core.finalize();
}

#[test]
fn chapter_fourteen_clock_examples() {
    let mut blocks = REFERENCE
        .split("```tero\n")
        .skip(1)
        .map(|fence| fence.split_once("```").unwrap().0);
    let mut source = format!(
        "from \"@tero/host\" import {{ Clock, Console, native_console }};\n{}",
        blocks.next().unwrap()
    );
    for block in blocks {
        if let Some(valid) = block.strip_prefix("// Valid\n")
            && valid.contains("needs Clock, Tasks, Suppliers")
            && !source.contains(valid)
        {
            source.push_str(valid);
        }
    }
    source.push_str(FIXTURES);
    let bytes = clock::emit_with_clock(&source, Roots::Every, invoke_rooted_examples);
    let (stdout, events) = printed(&run_everywhere("chapter14", &bytes, &Host::FakeClock));
    let mut expected: Vec<_> = (1..=5)
        .map(|ms| format!(r#"{{"event":"wake","nanos":"{ms}000000"}}"#))
        .collect();
    expected.push(exit_line(0));
    assert_eq!(
        events, expected,
        "[tasks.within.clock] [host.test.fake_clock_form]"
    );
    assert_eq!(
        stdout,
        format!(
            "{}checked true true true true true\n",
            "wait tea shop\nresume\n".repeat(5)
        ),
        "[tasks.within.caller] [tasks.all.order]"
    );
}
