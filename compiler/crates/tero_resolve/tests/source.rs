use tero_ast::{NodeIdGen, Program};
use tero_base::{BuildMode, Diagnostic, Diagnostics, FileKind, Origin, SourceMap, VirtualProject};
use tero_library::{Intrinsic, IntrinsicFunction, StdModule};
use tero_project::{ModuleId, ModuleInfo, ModuleKind, ProjectGraph, ResolvedImport};
use tero_resolve::{DefKind, Res, Resolved, resolve};
use tero_rules::{expressions, functions, names, prelude, types};

struct Compiled {
    resolved: Resolved,
    diagnostics: Vec<Diagnostic>,
    sources: SourceMap,
}

impl Compiled {
    fn rules(&self) -> Vec<String> {
        self.diagnostics
            .iter()
            .map(|diagnostic| match diagnostic.rule_id() {
                Some(rule) => rule.as_str().to_string(),
                None => diagnostic.code.to_string(),
            })
            .collect()
    }

    fn only(&self) -> String {
        let rules = self.rules();
        assert_eq!(rules.len(), 1, "{}", self.rendered());
        rules[0].clone()
    }

    fn clean(&self) {
        assert!(self.diagnostics.is_empty(), "{}", self.rendered());
    }

    fn rendered(&self) -> String {
        self.diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(&self.sources))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn module_for(graph: &mut ProjectGraph, path: &str, kind: ModuleKind) -> ModuleId {
    if let Some(existing) = graph.modules.iter().find(|module| module.path == path) {
        return existing.id;
    }
    let id = ModuleId(graph.modules.len() as u32);
    graph.modules.push(ModuleInfo {
        id,
        path: path.to_string(),
        kind,
        source_files: Vec::new(),
        test_files: Vec::new(),
        module_file: None,
        parent: None,
        children: Vec::new(),
        layer: None,
        uses: Vec::new(),
        exports: Vec::new(),
    });
    id
}

fn compile(files: &[(&str, &str)]) -> Compiled {
    let mut project = VirtualProject::new();
    for (path, text) in files {
        project.insert(path, text);
    }
    let mode = BuildMode::Tests { integration: true };
    let mut sources = SourceMap::from_project(&project, mode);
    for file in tero_library::FILES {
        sources.add(file.path, file.text, FileKind::Library, Origin::Library);
    }
    let mut diagnostics = Diagnostics::new();
    let mut ids = NodeIdGen::default();
    let mut parsed = Vec::new();
    for file in sources.files() {
        if matches!(file.origin, Origin::Missing | Origin::Excluded) {
            continue;
        }
        let tokens = tero_lexer::lex(file, &mut diagnostics);
        parsed.push(tero_parser::parse(
            file,
            &tokens,
            &mut ids,
            &mut diagnostics,
        ));
    }
    assert!(
        diagnostics.is_empty(),
        "syntax: {:?}",
        diagnostics.into_vec()
    );
    let program = Program { files: parsed };
    let mut graph = ProjectGraph::default();
    for module in StdModule::ALL {
        module_for(&mut graph, module.path(), ModuleKind::Standard(module));
    }
    for file in &program.files {
        let source = sources.get(file.file);
        let folder = source
            .path
            .rsplit_once('/')
            .map(|(folder, _)| folder)
            .unwrap_or("");
        match source.kind {
            FileKind::Project | FileKind::Module => continue,
            FileKind::Library => {
                let module = StdModule::from_path(folder).expect("a library folder");
                let id = graph.standard(module).expect("a standard module");
                graph.file_modules.push((file.file, id));
            }
            _ => {
                let id = module_for(&mut graph, folder, ModuleKind::Project);
                graph.file_modules.push((file.file, id));
            }
        }
    }
    for file in &program.files {
        for (index, import) in file.imports.iter().enumerate() {
            if let Some(module) = graph
                .modules
                .iter()
                .find(|module| module.path == import.path)
            {
                graph.imports.push(ResolvedImport {
                    file: file.file,
                    import_index: index as u32,
                    module: module.id,
                });
            }
        }
    }
    let mut resolution = Diagnostics::new();
    let resolved = resolve(&sources, &program, &graph, &mut resolution);
    Compiled {
        resolved,
        diagnostics: resolution.into_vec(),
        sources,
    }
}

fn app(text: &str) -> Compiled {
    compile(&[("app/main.tero", text)])
}

const SHARED: &str = "
type Invoice = {
  id: Int,
  amount: Int,
  customer: Int,
};

type Stage =
  | NotDue
  | Final { sent_on: Int }
  | Late { sent_on: Int };

fn Invoice.is_large(invoice: Invoice) -> Bool {
  return invoice.amount == 1_000i;
}

fn keep(items: Array<Invoice>, _: (Invoice) => Bool) -> Array<Invoice> {
  return items;
}
";

fn with_shared(extra: &str) -> Compiled {
    app(&format!("{SHARED}\n{extra}"))
}

#[test]
fn the_real_library_resolves_without_a_diagnostic() {
    compile(&[]).clean();
}

#[test]
fn the_real_library_gives_intrinsics_to_its_bodiless_declarations() {
    let compiled = compile(&[]);
    let intrinsics = compiled
        .resolved
        .defs
        .iter()
        .filter(|def| def.intrinsic.is_some())
        .count();
    assert!(intrinsics >= 20, "{intrinsics}");
    let found = |name: &str| {
        compiled
            .resolved
            .defs
            .iter()
            .find(|def| def.name == name && def.namespace.is_none())
            .unwrap_or_else(|| panic!("no {name}"))
    };
    assert!(found("native_console").intrinsic.is_some());
    assert!(matches!(found("Option").kind, DefKind::Type));
    assert!(found("Option").intrinsic.is_none());
}

#[test]
fn a_type_in_the_wrong_case_is_rejected_from_source() {
    let compiled = app("type stage =\n  | NotDue\n  | Final { sent_on: Int };\n");
    assert_eq!(compiled.only(), "names.case.pascal");
}

#[test]
fn a_function_in_the_wrong_case_is_rejected_from_source() {
    let compiled = with_shared("fn FirstStage() -> Stage {\n  return Stage.NotDue;\n}\n");
    assert_eq!(compiled.only(), "names.case.snake");
}

#[test]
fn a_block_name_is_gone_after_its_block_in_source() {
    let compiled = with_shared(
        "fn total(invoice: Invoice) -> Int {
  let with_tax = {
    let tax = invoice.amount;
    return invoice.amount + tax;
  };
  return with_tax + tax;
}",
    );
    assert_eq!(compiled.only(), names::scope::BLOCK.as_str());
}

#[test]
fn shadowing_a_parameter_is_rejected_from_source() {
    let compiled = app("fn total(amount: Int, tax: Int) -> Int {
  let amount = amount + tax;
  return amount;
}");
    assert_eq!(compiled.only(), names::shadow::NONE.as_str());
}

#[test]
fn a_function_value_parameter_cannot_reuse_a_bound_name_in_source() {
    let compiled = with_shared(
        "fn same_customer(invoice: Invoice, invoices: Array<Invoice>) -> Array<Invoice> {
  let customer = invoice.customer;
  return keep(invoices, (invoice) => invoice.customer == customer);
}",
    );
    assert_eq!(compiled.only(), names::shadow::FUNCTION_VALUE.as_str());
}

#[test]
fn separate_function_values_and_arms_share_names_in_source() {
    let compiled = with_shared(
        "fn same_customer(invoice: Invoice, invoices: Array<Invoice>) -> Array<Invoice> {
  let customer = invoice.customer;
  return keep(invoices, (other) => other.customer == customer);
}

fn sent(stage: Stage) -> Int {
  return match stage {
    Stage.Final { sent_on } => sent_on,
    Stage.Late { sent_on } => sent_on,
    Stage.NotDue => 0i,
  };
}",
    );
    compiled.clean();
}

#[test]
fn an_unused_let_is_rejected_from_source() {
    let compiled = with_shared(
        "fn label(invoice: Invoice) -> String {
  let days = 3i;
  return \"{invoice.id}\";
}",
    );
    assert_eq!(compiled.only(), names::unused::BINDING.as_str());
}

#[test]
fn a_record_pattern_with_rest_binds_only_what_it_names() {
    let compiled = with_shared(
        "fn label(invoice: Invoice) -> String {
  let Invoice { id, ... } = invoice;
  return \"{id}\";
}",
    );
    compiled.clean();
}

#[test]
fn an_or_pattern_shares_one_binder_in_source() {
    let compiled = with_shared(
        "fn sent(stage: Stage) -> Int {
  return match stage {
    Stage.Final { sent_on } | Stage.Late { sent_on } => sent_on,
    Stage.NotDue => 0i,
  };
}",
    );
    compiled.clean();
    let locals = compiled
        .resolved
        .locals
        .iter()
        .filter(|local| local.name == "sent_on")
        .count();
    assert_eq!(locals, 1);
}

#[test]
fn template_placeholders_and_interpolations_are_names_in_source() {
    let compiled = app("fn code(text: String) -> String {
  return match text {
    \"inv_{number}\" => \"n{number}\",
    other => other,
  };
}");
    compiled.clean();
}

#[test]
fn an_unused_template_placeholder_is_rejected_from_source() {
    let compiled = app("fn code(text: String) -> Int {
  return match text {
    \"inv_{number}\" => 1i,
    _ => 0i,
  };
}");
    assert_eq!(compiled.only(), names::unused::BINDING.as_str());
}

#[test]
fn qualified_calls_resolve_and_bare_calls_to_members_are_rejected() {
    let good = with_shared(
        "fn review(invoice: Invoice) -> Bool {
  return Invoice.is_large(invoice);
}",
    );
    good.clean();
    let member = good
        .resolved
        .defs
        .iter()
        .find(|def| def.name == "is_large")
        .unwrap();
    assert!(member.namespace.is_some());
    let bad = with_shared(
        "fn review(invoice: Invoice) -> Bool {
  return is_large(invoice);
}",
    );
    assert_eq!(bad.only(), expressions::call::QUALIFIED.as_str());
}

#[test]
fn a_declared_functions_name_is_not_a_value_in_source() {
    let compiled = with_shared(
        "fn use_it(items: Array<Invoice>) -> Array<Invoice> {
  return keep(items, Invoice.is_large);
}",
    );
    assert_eq!(compiled.only(), expressions::call::FUNCTION_VALUE.as_str());
}

#[test]
fn a_variant_is_always_qualified_in_source() {
    let compiled = app("fn some() -> Option<Int> {\n  return Some { value: 1i };\n}");
    assert_eq!(compiled.only(), types::variant::QUALIFIED.as_str());
    app("fn some() -> Option<Int> {\n  return Option.Some { value: 1i };\n}").clean();
}

#[test]
fn a_function_in_a_prelude_types_namespace_is_rejected_in_source() {
    let compiled = app("fn Array.second(_: Array<Int>) -> Int {\n  return 1i;\n}");
    assert_eq!(compiled.only(), functions::namespace::OWNER_MODULE.as_str());
}

#[test]
fn a_program_cannot_declare_a_prelude_name_in_source() {
    let compiled = app("type Option = {};\n");
    assert_eq!(compiled.only(), prelude::NAME_CLASH.as_str());
}

#[test]
fn imports_bring_names_into_their_own_file_only_in_source() {
    let types_file = ("billing/invoice.tero", "type Invoice = { id: Int };\n");
    let importing = (
        "app/a.tero",
        "from \"billing\" import { Invoice };\nfn first(invoice: Invoice) -> Int {\n  return invoice.id;\n}\n",
    );
    let bare = (
        "app/b.tero",
        "fn second(invoice: Invoice) -> Int {\n  return invoice.id;\n}\n",
    );
    let compiled = compile(&[types_file, importing, bare]);
    assert_eq!(compiled.only(), names::scope::IMPORT_FILE.as_str());
    compile(&[types_file, importing]).clean();
}

#[test]
fn a_rename_needs_a_collision_in_source() {
    let first = ("billing/invoice.tero", "type Invoice = { id: Int };\n");
    let second = ("stripe/invoice.tero", "type Invoice = { id: Int };\n");
    let renamed = (
        "app/a.tero",
        "from \"billing\" import { Invoice };\nfrom \"stripe\" import { Invoice as StripeInvoice };\nfn both(a: Invoice, b: StripeInvoice) -> Int {\n  return a.id + b.id;\n}\n",
    );
    compile(&[first, second, renamed]).clean();
    let pointless = (
        "app/a.tero",
        "from \"billing\" import { Invoice as BillingInvoice };\nfn one(a: BillingInvoice) -> Int {\n  return a.id;\n}\n",
    );
    assert_eq!(
        compile(&[first, pointless]).only(),
        tero_rules::modules::import::RENAME.as_str()
    );
}

#[test]
fn the_host_module_resolves_a_with_and_an_operation_in_source() {
    let compiled = app("from \"@tero/host\" import { Console, native_console };

fn main() -> ExitCode {
  with native_console();
  Console.print(\"hello\");
  return ExitCode.Success;
}");
    compiled.clean();
    assert!(compiled.resolved.main.is_some());
    let print = compiled
        .resolved
        .defs
        .iter()
        .find(|def| def.name == "print")
        .unwrap();
    assert!(matches!(print.kind, DefKind::Operation { .. }));
    assert!(
        compiled
            .resolved
            .names
            .values()
            .any(|res| *res == Res::Def(print.id))
    );
}

#[test]
fn a_machine_resolves_its_states_context_and_parameters_in_source() {
    let compiled = app("type CounterEvent =
  | Add { amount: Int };

type CounterContext = {
  total: Int,
};

machine Counter(seed: Int) -> Machine<CounterContext, CounterEvent, Never> {
  initial {
    return CounterContext { total: seed };
  }

  start state Counting {
    on CounterEvent.Add { amount } => stay set { total: context.total + amount };
  }

  final state Done;
}");
    compiled.clean();
    assert!(
        compiled
            .resolved
            .names
            .values()
            .any(|res| *res == Res::Context)
    );
}

#[test]
fn a_machine_parameter_is_not_in_scope_in_a_state_in_source() {
    let compiled = app("type TimerEvent =
  | Begin;

type TimerContext = {
  limit: Duration,
};

machine Timer(limit: Duration) -> Machine<TimerContext, TimerEvent, Never> {
  initial {
    return TimerContext { limit };
  }

  start state Idle {
    after limit => stay;
    on TimerEvent.Begin => stay;
  }
}");
    assert_eq!(compiled.only(), names::scope::MACHINE_PARAMETER.as_str());
}

#[test]
fn a_bare_state_name_outside_its_machine_is_rejected_in_source() {
    let compiled = app("type OrderEvent =
  | Pay;

machine OrderWorkflow() -> Machine<Unit, OrderEvent, Never> {
  start state Pending {
    on OrderEvent.Pay => Paid;
  }

  final state Paid;
}

fn is_paid(snapshot: Snapshot<OrderWorkflow>) -> Bool {
  return snapshot.state == Paid;
}");
    assert_eq!(compiled.only(), names::scope::STATE_NAME.as_str());
}

#[test]
fn tests_and_suites_resolve_in_a_test_file() {
    let compiled = compile(&[
        (
            "app/stage.tero",
            "fn double(value: Int) -> Int {\n  return value + value;\n}\n",
        ),
        (
            "app/stage_test.tero",
            "suite Doubles(days: Int) {
  \"keeps\" {
    let result = double(days);
    check Doubles(result);
  }
}

test \"doubles\" {
  let days = 14i;
  check Doubles(double(days));
}",
        ),
    ]);
    compiled.clean();
    let suite = compiled
        .resolved
        .defs
        .iter()
        .find(|def| def.name == "Doubles")
        .unwrap();
    assert_eq!(suite.kind, DefKind::Suite);
}

#[test]
fn an_unqualified_none_pattern_asks_for_its_type_in_source() {
    let compiled = app("fn first_amount(amounts: Option<Int>) -> Int {
  return match amounts {
    Some { value } => value,
    None => 0i,
  };
}");
    assert_eq!(
        compiled.rules(),
        vec!["types.variant.qualified", "types.variant.qualified"],
        "{}",
        compiled.rendered()
    );
}

#[test]
fn a_type_parameter_as_a_namespace_is_left_to_the_checker_in_source() {
    app("fn label<T>(item: T) -> String {\n  return T.label(item);\n}").clean();
}

#[test]
fn importing_a_name_a_library_module_does_not_declare_is_rejected_in_source() {
    let compiled = app(
        "from \"@tero/test\" import { NotInTheLibrary };\nfn first() -> Int {\n  return 1i;\n}",
    );
    assert_eq!(compiled.only(), "modules.visible.declarations");
    assert!(
        compiled
            .rendered()
            .contains("declares no `NotInTheLibrary`")
    );
}

#[test]
fn a_rename_without_a_collision_is_rejected_in_source() {
    let first = (
        "billing/invoices/base.tero",
        "type Invoice = { id: Int };\n",
    );
    let example = (
        "app/example.tero",
        "from \"billing/invoices\" import { Invoice as BillingInvoice };\n\ntype Reminder = { invoice: BillingInvoice };\n",
    );
    assert_eq!(compile(&[first, example]).only(), "modules.import.rename");
}

#[test]
fn an_import_the_file_never_uses_is_rejected_at_its_name_in_source() {
    let first = (
        "billing/invoices/base.tero",
        "type Invoice = { id: Int };\n\ntype InvoiceId = brand Int;\n",
    );
    let example = (
        "app/example.tero",
        "from \"billing/invoices\" import { Invoice, InvoiceId };\n\ntype Reminder = { invoice: Invoice };\n",
    );
    let compiled = compile(&[first, example]);
    assert_eq!(compiled.only(), "modules.import.unused");
    assert!(
        compiled.rendered().contains("`InvoiceId`"),
        "{}",
        compiled.rendered()
    );
}

#[test]
fn an_import_counts_as_used_in_a_type_a_call_a_pattern_and_a_capability_in_source() {
    let first = (
        "billing/invoices/base.tero",
        "type Invoice = { id: Int };\n\nfn Invoice.id_of(invoice: Invoice) -> Int {\n  return invoice.id;\n}\n\nfn standalone() -> Int {\n  return 1i;\n}\n",
    );
    let example = (
        "app/example.tero",
        "from \"billing/invoices\" import { Invoice, standalone };\n\nfn total(invoice: Invoice) -> Int {\n  return Invoice.id_of(invoice) + standalone();\n}\n",
    );
    compile(&[first, example]).clean();
}

#[test]
fn an_import_used_only_in_a_sibling_file_is_unused_in_its_own_file_in_source() {
    let first = (
        "billing/invoices/base.tero",
        "type Invoice = { id: Int };\n",
    );
    let importing = (
        "app/example.tero",
        "from \"billing/invoices\" import { Invoice };\n",
    );
    let using = ("app/other.tero", "type Reminder = { invoice: Invoice };\n");
    let rules = compile(&[first, importing, using]).rules();
    assert!(
        rules.contains(&"modules.import.unused".to_string()),
        "{rules:?}"
    );
}

const EXPECT_IMPORT: &str = "from \"@tero/test\" import { Expect, ExpectFailure };\n\n";

const EXPECT_CHECKS: [(&str, IntrinsicFunction); 10] = [
    ("equal", IntrinsicFunction::ExpectEqual),
    ("not_equal", IntrinsicFunction::ExpectNotEqual),
    ("at_most", IntrinsicFunction::ExpectAtMost),
    ("at_least", IntrinsicFunction::ExpectAtLeast),
    ("contains", IntrinsicFunction::ExpectContains),
    ("ok", IntrinsicFunction::ExpectOk),
    ("err", IntrinsicFunction::ExpectErr),
    ("fails", IntrinsicFunction::ExpectFails),
    ("some_value", IntrinsicFunction::ExpectSomeValue),
    ("none", IntrinsicFunction::ExpectNone),
];

const EXPECT_ROUTINES: [&str; 2] = ["every", "some"];

fn expect_user(body: &str) -> Compiled {
    app(&format!("{EXPECT_IMPORT}{body}"))
}

#[test]
fn the_test_module_exports_expect_and_its_failure_type_in_source() {
    expect_user("fails ExpectFailure\nfn one() -> Unit {\n  try Expect.equal(1i, 1i);\n}").clean();
}

#[test]
fn ten_checks_of_the_expect_namespace_are_catalogued_intrinsics_and_every_and_some_are_tero_routines_in_source()
 {
    let compiled =
        expect_user("fails ExpectFailure\nfn one() -> Unit {\n  try Expect.equal(1i, 1i);\n}");
    compiled.clean();
    let namespaced: Vec<(&str, Option<Intrinsic>)> = compiled
        .resolved
        .defs
        .iter()
        .filter(|def| {
            def.namespace
                .is_some_and(|namespace| compiled.resolved.def(namespace).name == "Expect")
        })
        .map(|def| (def.name.as_str(), def.intrinsic))
        .collect();
    assert_eq!(
        namespaced.len(),
        EXPECT_CHECKS.len() + EXPECT_ROUTINES.len(),
        "{namespaced:?}"
    );
    for (name, function) in EXPECT_CHECKS {
        assert!(
            namespaced.contains(&(name, Some(Intrinsic::Function(function)))),
            "{name}"
        );
    }
    for name in EXPECT_ROUTINES {
        assert!(namespaced.contains(&(name, None)), "{name}");
    }
}

#[test]
fn expect_needs_an_import_in_source() {
    let compiled = app("fails ExpectFailure\nfn one() -> Unit {\n  try Expect.equal(1i, 1i);\n}");
    assert_eq!(
        compiled.rules(),
        vec!["prelude.no_import", "modules.import.type_namespace"],
        "{}",
        compiled.rendered()
    );
}

#[test]
fn a_program_cannot_declare_a_function_in_the_expect_namespace_in_source() {
    let compiled = expect_user(
        "fn Expect.extra() -> Unit {\n  let _ = ExpectFailure.Mismatch { path: \"\", expected: \"\", actual: \"\" };\n}",
    );
    assert_eq!(compiled.only(), functions::namespace::OWNER_MODULE.as_str());
}

#[test]
fn a_program_cannot_declare_its_own_expect_next_to_the_import_in_source() {
    let compiled = expect_user("type Expect = {};\n");
    assert_eq!(compiled.rules()[0], names::space::PASCAL_TOP.as_str());
}

#[test]
fn the_test_module_declares_no_other_name_in_source() {
    let compiled = app("from \"@tero/test\" import { Expects };\n");
    assert_eq!(compiled.only(), "modules.visible.declarations");
}
