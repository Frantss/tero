mod app;

use app::*;

const NEEDS: &str = "[tasks.capability.needs]";
const FIRST_RESULT: &str = "[tasks.first.result]";
const WITHIN_CALLER: &str = "[tasks.within.caller]";
const LIMIT_REQUIRED: &str = "[tasks.limit.required]";
const NO_FAIL: &str = "[failures.lambda.no_fail]";
const HANDLER_FORM: &str = "[tasks.capability.handler_form] undecided";

const DECLARATIONS: &str = "type ProductId = brand String;

type SupplierId = brand String;

type SupplierFailure =
  | Unavailable
  | Refused { reason: String };

effect Suppliers {
  fails SupplierFailure
  price(product: ProductId, supplier: SupplierId) -> Decimal;
}

type QuoteRequest = {
  product: ProductId,
  supplier: SupplierId,
};

needs Suppliers
fails SupplierFailure
fn price_of(request: QuoteRequest) -> Decimal {
  return try Suppliers.price(request.product, request.supplier);
}

";

fn program(functions: &str) -> String {
    format!(
        "from \"@tero/host\" import {{ Clock }};\n\n{DECLARATIONS}{functions}\nfn main() -> ExitCode {{\n  return ExitCode.Success;\n}}\n"
    )
}

#[test]
fn a_function_that_calls_tasks_without_listing_it_breaks_the_capability_rule() {
    rejected(
        &program(
            "needs Suppliers\nfn prices(requests: Array<QuoteRequest>) -> Array<Result<Decimal, SupplierFailure>> {\n  return Tasks.all(requests, 5i, (request) => catch price_of(request));\n}\n",
        ),
        &[NEEDS],
    );
    accepted(&program(
        "needs Tasks, Suppliers\nfn prices(requests: Array<QuoteRequest>) -> Array<Result<Decimal, SupplierFailure>> {\n  return Tasks.all(requests, 5i, (request) => catch price_of(request));\n}\n",
    ));
}

#[test]
fn the_function_given_to_first_returns_a_result() {
    let wrong = |body: &str| {
        program(&format!(
            "needs Tasks\nfn any_price(suppliers: Array<SupplierId>) -> Result<Decimal, Array<SupplierFailure>> {{\n  return Tasks.first(suppliers, 3i, {body});\n}}\n"
        ))
    };
    rejected(&wrong("(_) => 1.0d"), &[FIRST_RESULT]);
    rejected(&wrong("(_) => { return 1.0d; }"), &[FIRST_RESULT]);
    accepted(&program(
        "needs Tasks, Suppliers\nfn fastest(product: ProductId, suppliers: Array<SupplierId>) -> Result<Decimal, Array<SupplierFailure>> {\n  return Tasks.first(suppliers, 3i, (supplier) => catch Suppliers.price(product, supplier));\n}\n",
    ));
}

#[test]
fn a_call_to_within_is_marked_and_its_timeout_is_handled_or_listed() {
    let within = |lines: &str, body: &str| {
        program(&format!(
            "needs Clock, Tasks, Suppliers\n{lines}fn price_in_time(request: QuoteRequest) -> Result<Decimal, SupplierFailure> {{\n  return {body};\n}}\n"
        ))
    };
    let run = "Tasks.within(Duration.seconds(2i), () => catch price_of(request))";
    rejected(&within("fails TimedOut\n", run), &[WITHIN_CALLER]);
    rejected(
        &within("fails SupplierFailure\n", &format!("try {run}")),
        &[WITHIN_CALLER],
    );
    rejected(&within("", &format!("try {run}")), &[WITHIN_CALLER]);
    accepted(&within("fails TimedOut\n", &format!("try {run}")));
    accepted(&program(
        "needs Clock, Tasks, Suppliers\nfn quote(request: QuoteRequest) -> Result<Result<Decimal, SupplierFailure>, TimedOut> {\n  return catch Tasks.within(Duration.seconds(2i), () => catch price_of(request));\n}\n",
    ));
}

#[test]
fn a_function_given_to_a_task_operation_cannot_fail() {
    rejected(
        &program(
            "needs Tasks, Suppliers\nfails SupplierFailure\nfn prices(requests: Array<QuoteRequest>) -> Array<Decimal> {\n  return Tasks.all(requests, 5i, (request) => try price_of(request));\n}\n",
        ),
        &[NO_FAIL],
    );
}

#[test]
fn all_and_first_take_a_limit() {
    rejected(
        &program(
            "needs Tasks, Suppliers\nfn prices(requests: Array<QuoteRequest>) -> Array<Result<Decimal, SupplierFailure>> {\n  return Tasks.all(requests, (request) => catch price_of(request));\n}\n",
        ),
        &[LIMIT_REQUIRED],
    );
    rejected(
        &program(
            "needs Tasks, Suppliers\nfn fastest(product: ProductId, suppliers: Array<SupplierId>) -> Result<Decimal, Array<SupplierFailure>> {\n  return Tasks.first(suppliers, (supplier) => catch Suppliers.price(product, supplier));\n}\n",
        ),
        &[LIMIT_REQUIRED],
    );
}

#[test]
fn a_handler_for_tasks_is_undecided() {
    rejected(
        &program(
            "handler sequential() -> Tasks {\n  all(items, _, run) {\n    return Array.map(items, run);\n  }\n\n  first(_, _, _) {\n    return Result.Err { error: Array.empty() };\n  }\n\n  within(_, run) {\n    return run();\n  }\n}\n",
        ),
        &[HANDLER_FORM],
    );
}
