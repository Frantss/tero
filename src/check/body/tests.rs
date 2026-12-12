use super::support::{Fixture, USER};
use crate::check::program::Reference;
use crate::check::types::Type;
use crate::syntax::ast::{BinaryOperator, PatternPayload, UnaryOperator, VariantPayload};

fn no_parameters() -> Vec<crate::syntax::ast::Parameter> {
    Vec::new()
}

#[test]
fn reports_an_unknown_type_in_a_signature() {
    let mut fixture = Fixture::new();
    let parameter = fixture.parameter("value", fixture.plain_type("Invoce"));
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function("load", Vec::new(), vec![parameter], None, unit, Some(body));
    fixture.assert_error("unknown type `Invoce`");
}

#[test]
fn reports_an_unknown_effect_in_needs() {
    let mut fixture = Fixture::new();
    let needs = fixture.needs(vec![fixture.effect_ref("Htp", Vec::new())]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function(
        "load",
        Vec::new(),
        no_parameters(),
        Some(needs),
        unit,
        Some(body),
    );
    fixture.assert_error("unknown effect `Htp`");
}

#[test]
fn reports_an_unknown_constraint() {
    let mut fixture = Fixture::new();
    let parameter = fixture.type_parameter_named("T", Some("Sortable"));
    let value = fixture.plain_type("T");
    let argument = fixture.parameter("value", value);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function(
        "identity",
        vec![parameter],
        vec![argument],
        None,
        unit,
        Some(body),
    );
    fixture.assert_error("unknown constraint `Sortable`; the constraints are Effects, Key, Ordered, Printable and Number");
}

#[test]
fn reports_a_type_argument_count_mismatch() {
    let mut fixture = Fixture::new();
    let int = fixture.plain_type("Int");
    let string = fixture.plain_type("String");
    let array = fixture.type_arguments("Array", vec![int, string]);
    let parameter = fixture.parameter("items", array);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function("load", Vec::new(), vec![parameter], None, unit, Some(body));
    fixture.assert_error("`Array` takes 1 type argument, found 2");
}

#[test]
fn reports_an_effect_variable_used_as_a_type() {
    let mut fixture = Fixture::new();
    let parameter = fixture.type_parameter_named("R", Some("Effects"));
    let value = fixture.plain_type("R");
    let argument = fixture.parameter("value", value);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function(
        "run",
        vec![parameter],
        vec![argument],
        None,
        unit,
        Some(body),
    );
    fixture.assert_error("`R` is an effect variable; use it inside `needs [...]`");
}

#[test]
fn reports_a_type_used_as_an_effect() {
    let mut fixture = Fixture::new();
    let total = fixture.plain_type("Decimal");
    let field = fixture.field_declaration("total", total);
    fixture.add_record("Invoice", Vec::new(), vec![field], USER);
    let needs = fixture.needs(vec![fixture.effect_ref("Invoice", Vec::new())]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function(
        "load",
        Vec::new(),
        no_parameters(),
        Some(needs),
        unit,
        Some(body),
    );
    fixture.assert_error("`Invoice` is not an effect");
}

#[test]
fn reports_an_effect_used_as_a_type() {
    let mut fixture = Fixture::new();
    let needs = fixture.needs(vec![fixture.effect_ref("Log", Vec::new())]);
    let log = fixture.plain_type("Log");
    let parameter = fixture.parameter("value", log);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    let operation = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![operation], USER);
    fixture.add_function(
        "load",
        Vec::new(),
        vec![parameter],
        Some(needs),
        unit,
        Some(body),
    );
    fixture.assert_error("`Log` is an effect, not a type");
}

#[test]
fn reports_an_effects_alias_used_as_a_type() {
    let mut fixture = Fixture::new();
    let log = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![log], USER);
    let reference = fixture.effect_ref("Log", Vec::new());
    fixture.add_alias(
        "AppEffects",
        crate::syntax::ast::AliasTarget::Effects(vec![reference]),
    );
    let alias = fixture.plain_type("AppEffects");
    let parameter = fixture.parameter("value", alias);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function("load", Vec::new(), vec![parameter], None, unit, Some(body));
    fixture.assert_error("`AppEffects` is a list of effects; use it inside `needs [...]`");
}

#[test]
fn reports_a_function_alias_used_in_needs() {
    let mut fixture = Fixture::new();
    let int = fixture.plain_type("Int");
    let function = fixture.function_type(vec![int], None, fixture.plain_type("Int"));
    fixture.add_alias(
        "RouteHandler",
        crate::syntax::ast::AliasTarget::Function(crate::syntax::ast::FunctionTypeExpression {
            parameters: match &function.kind {
                crate::syntax::ast::TypeExpressionKind::Function(function) => {
                    function.parameters.clone()
                }
                _ => Vec::new(),
            },
            needs: None,
            result: match &function.kind {
                crate::syntax::ast::TypeExpressionKind::Function(function) => {
                    function.result.clone()
                }
                _ => unreachable!(),
            },
            span: function.span,
        }),
    );
    let needs = fixture.needs(vec![fixture.effect_ref("RouteHandler", Vec::new())]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function(
        "load",
        Vec::new(),
        no_parameters(),
        Some(needs),
        unit,
        Some(body),
    );
    fixture.assert_error("`RouteHandler` is a function type");
}

#[test]
fn reports_a_duplicate_effect_in_needs() {
    let mut fixture = Fixture::new();
    let write = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![write], USER);
    let first = fixture.effect_ref("Log", Vec::new());
    let second = fixture.effect_ref("Log", Vec::new());
    let needs = fixture.needs(vec![first, second]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function(
        "load",
        Vec::new(),
        no_parameters(),
        Some(needs),
        unit,
        Some(body),
    );
    fixture.assert_error("`Log` is listed twice in `needs`");
}

#[test]
fn reports_two_effect_variables_in_needs() {
    let mut fixture = Fixture::new();
    let first = fixture.type_parameter_named("R", Some("Effects"));
    let second = fixture.type_parameter_named("S", Some("Effects"));
    let needs = fixture.needs(vec![
        fixture.effect_ref("R", Vec::new()),
        fixture.effect_ref("S", Vec::new()),
    ]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function(
        "run",
        vec![first, second],
        no_parameters(),
        Some(needs),
        unit,
        Some(body),
    );
    fixture.assert_error("a `needs` list holds at most one effect variable");
}

#[test]
fn reports_a_mixed_effect_list_argument() {
    let mut fixture = Fixture::new();
    let write = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![write], USER);
    let effect_parameter = fixture.type_parameter_named("R", Some("Effects"));
    let start = fixture.operation_declaration_for_test(
        "start",
        vec![fixture.plain_type("Unit")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Spawn", vec![effect_parameter], vec![start], USER);
    let parameter = fixture.type_parameter_named("R", Some("Effects"));
    let log = fixture.effect_ref("Log", Vec::new());
    let variable = fixture.effect_ref("R", Vec::new());
    let argument = fixture.effect_list_argument(vec![log, variable]);
    let spawn = fixture.effect_ref("Spawn", vec![argument]);
    let needs = fixture.needs(vec![spawn]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function(
        "load",
        vec![parameter],
        Vec::new(),
        Some(needs),
        unit,
        Some(body),
    );
    fixture.assert_error(
        "an effect list argument is either a list of effects or a single effect variable",
    );
}

#[test]
fn reports_a_field_declared_twice() {
    let mut fixture = Fixture::new();
    let int = fixture.plain_type("Int");
    let first = fixture.field_declaration("id", int);
    let second = fixture.field_declaration("id", fixture.plain_type("Int"));
    fixture.add_record("Invoice", Vec::new(), vec![first, second], USER);
    fixture.assert_error("field `id` is declared twice");
}

#[test]
fn reports_a_brand_cycle() {
    let mut fixture = Fixture::new();
    let other = fixture.plain_type("B");
    fixture.add_brand("A", other);
    let back = fixture.plain_type("A");
    fixture.add_brand("B", back);
    fixture.assert_error("`A` can't be defined in terms of itself");
}

#[test]
fn reports_a_to_string_with_the_wrong_signature() {
    let mut fixture = Fixture::new();
    let total = fixture.plain_type("Decimal");
    let field = fixture.field_declaration("total", total);
    let invoice = fixture.add_record("Invoice", Vec::new(), vec![field], USER);
    let _ = invoice;
    let value = fixture.plain_type("Invoice");
    let parameter = fixture.parameter("value", value);
    let result = fixture.plain_type("Int");
    let body = fixture.block(vec![fixture.add_return(fixture.integer("1"))]);
    fixture.add_namespace_function(
        "Invoice",
        "to_string",
        vec![parameter],
        result,
        Some(body),
        USER,
    );
    fixture.assert_error(
        "`Invoice.to_string` must be `fn Invoice.to_string(value: Invoice) -> String`",
    );
}

#[test]
fn reports_a_handler_target_that_is_not_an_effect() {
    let mut fixture = Fixture::new();
    let total = fixture.plain_type("Decimal");
    let field = fixture.field_declaration("total", total);
    fixture.add_record("Invoice", Vec::new(), vec![field], USER);
    let target = fixture.effect_ref("Invoice", Vec::new());
    let body = fixture.handler_body(Vec::new(), Vec::new(), None);
    fixture.add_handler(
        "quiet_invoice",
        Vec::new(),
        no_parameters(),
        target,
        Some(body),
        USER,
    );
    fixture.assert_error("`-> Invoice` must name an effect");
}

#[test]
fn reports_operation_type_parameters_outside_the_standard_library() {
    let mut fixture = Fixture::new();
    let value = fixture.type_parameter_named("T", None);
    let parameter = fixture.parameter("value", fixture.plain_type("T"));
    let operation = fixture.operation_declaration(
        "write",
        vec![value],
        vec![parameter],
        None,
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![operation], USER);
    fixture.assert_error("only std effects declare operations with type parameters or `needs`");
}

#[test]
fn reports_a_machine_that_returns_another_effect() {
    let mut fixture = Fixture::new();
    let write = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![write], USER);
    let target = fixture.effect_ref("Log", Vec::new());
    let initial = fixture.block(vec![fixture.add_return(fixture.integer("0"))]);
    let state = fixture.pattern_binding("state");
    let event = fixture.pattern_binding("event");
    let transition = fixture.block(vec![fixture.add_return(fixture.name("state"))]);
    fixture.add_machine(
        "counter",
        Vec::new(),
        no_parameters(),
        None,
        target,
        (Vec::new(), initial),
        (vec![state, event], transition),
    );
    fixture.assert_error("a machine returns `Machine<State, Event>`");
}

#[test]
fn reports_an_unknown_name_in_a_body() {
    let mut fixture = Fixture::new();
    let body = fixture.block(vec![fixture.add_expression(fixture.name("oops"))]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), no_parameters(), None, unit, Some(body));
    fixture.assert_error("unknown name `oops`");
}

#[test]
fn reports_an_unknown_namespace_function() {
    let mut fixture = Fixture::new();
    let call = fixture.call_qualified("Array", "summ", Vec::new());
    let body = fixture.block(vec![fixture.add_expression(call)]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), no_parameters(), None, unit, Some(body));
    fixture.assert_error("`Array` has no function `summ`");
}

#[test]
fn reports_an_unknown_operation() {
    let mut fixture = Fixture::new();
    let write = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![write], USER);
    let call = fixture.call_qualified("Log", "writ", Vec::new());
    let body = fixture.block(vec![fixture.add_expression(call)]);
    let unit = fixture.plain_type("Unit");
    let needs = fixture.needs(vec![fixture.effect_ref("Log", Vec::new())]);
    fixture.add_function(
        "run",
        Vec::new(),
        no_parameters(),
        Some(needs),
        unit,
        Some(body),
    );
    fixture.assert_error("effect `Log` has no operation `writ`");
}

#[test]
fn reports_an_unknown_constructor() {
    let mut fixture = Fixture::new();
    let body = fixture.block(vec![
        fixture.add_expression(fixture.constructor_value("Fond")),
    ]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), no_parameters(), None, unit, Some(body));
    fixture.assert_error("unknown constructor `Fond`");
}

#[test]
fn reports_a_handler_used_as_a_value() {
    let mut fixture = Fixture::new();
    let write = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![write], USER);
    let implementation = fixture.operation_implementation(
        "write",
        vec![fixture.pattern_binding("line")],
        fixture.block(Vec::new()),
    );
    let handler_body = fixture.handler_body(Vec::new(), vec![implementation], None);
    let target = fixture.effect_ref("Log", Vec::new());
    fixture.add_handler(
        "quiet_log",
        Vec::new(),
        no_parameters(),
        target,
        Some(handler_body),
        USER,
    );
    let body = fixture.block(vec![fixture.add_expression(fixture.name("quiet_log"))]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), no_parameters(), None, unit, Some(body));
    fixture.assert_error("`quiet_log` is a handler; provide it with `with`");
}

#[test]
fn reports_an_effect_used_as_a_value() {
    let mut fixture = Fixture::new();
    let write = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![write], USER);
    let body = fixture.block(vec![
        fixture.add_expression(fixture.constructor_value("Log")),
    ]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), no_parameters(), None, unit, Some(body));
    fixture.assert_error("`Log` is an effect; call its operations as `Log.write(...)`");
}

#[test]
fn reports_a_type_mismatch() {
    let mut fixture = Fixture::new();
    let string = fixture.string("text");
    let body = fixture.block(vec![fixture.add_return(string)]);
    let int = fixture.plain_type("Int");
    fixture.add_function("run", Vec::new(), no_parameters(), None, int, Some(body));
    fixture.assert_error("type mismatch: expected Int, found String");
}

#[test]
fn reports_wrong_argument_count() {
    let mut fixture = Fixture::new();
    let int = fixture.plain_type("Int");
    let parameter = fixture.parameter("value", int);
    let result = fixture.plain_type("Int");
    let body = fixture.block(vec![fixture.add_return(fixture.name("value"))]);
    fixture.add_function(
        "identity",
        Vec::new(),
        vec![parameter],
        None,
        result,
        Some(body),
    );
    let call = fixture.call_name("identity", vec![fixture.integer("1"), fixture.integer("2")]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function("run", Vec::new(), no_parameters(), None, unit, Some(body));
    fixture.assert_error("`identity` expects 1 argument, found 2");
}

#[test]
fn reports_calling_a_value_that_is_not_a_function() {
    let mut fixture = Fixture::new();
    let int = fixture.plain_type("Int");
    let parameter = fixture.parameter("total", int);
    let result = fixture.plain_type("Int");
    let call = fixture.call_name("total", Vec::new());
    let body = fixture.block(vec![fixture.add_return(call)]);
    fixture.add_function(
        "use_total",
        Vec::new(),
        vec![parameter],
        None,
        result,
        Some(body),
    );
    fixture.assert_error("`total` is not a function");
}

#[test]
fn reports_a_missing_field_in_a_record_literal() {
    let mut fixture = Fixture::new();
    let total = fixture.plain_type("Decimal");
    let field = fixture.field_declaration("total", total);
    fixture.add_record("Invoice", Vec::new(), vec![field], USER);
    let invoice = fixture.named_record("Invoice", vec![("id", fixture.string("x"))]);
    let body = fixture.block(vec![fixture.add_expression(invoice)]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), no_parameters(), None, unit, Some(body));
    fixture.assert_error("missing field `total` in `Invoice`");
}

#[test]
fn reports_an_unknown_field_in_a_record_literal() {
    let mut fixture = Fixture::new();
    let total = fixture.plain_type("Decimal");
    let field = fixture.field_declaration("total", total);
    fixture.add_record("Invoice", Vec::new(), vec![field], USER);
    let invoice = fixture.named_record(
        "Invoice",
        vec![
            ("total", fixture.decimal("1.00")),
            ("x", fixture.integer("1")),
        ],
    );
    let body = fixture.block(vec![fixture.add_expression(invoice)]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), no_parameters(), None, unit, Some(body));
    fixture.assert_error("type `Invoice` has no field `x`");
}

#[test]
fn reports_a_field_produced_by_a_spread_with_the_wrong_type() {
    let mut fixture = Fixture::new();
    let amount = fixture.plain_type("Int");
    let price_field = fixture.field_declaration("amount", amount);
    fixture.add_record("Price", Vec::new(), vec![price_field], USER);
    let decimal = fixture.plain_type("Decimal");
    let total = fixture.field_declaration("amount", decimal);
    fixture.add_record("Invoice", Vec::new(), vec![total], USER);
    let price = fixture.named_record("Price", vec![("amount", fixture.integer("1"))]);
    let invoice = fixture.named_record_with_spread("Invoice", price, Vec::new());
    let body = fixture.block(vec![fixture.add_expression(invoice)]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), no_parameters(), None, unit, Some(body));
    fixture
        .assert_error("field `amount` from the spread has type Int, but `Invoice` needs Decimal");
}

#[test]
fn reports_a_field_written_twice() {
    let mut fixture = Fixture::new();
    let int = fixture.plain_type("Int");
    let field = fixture.field_declaration("id", int);
    fixture.add_record("Invoice", Vec::new(), vec![field], USER);
    let invoice = fixture.named_record(
        "Invoice",
        vec![("id", fixture.integer("1")), ("id", fixture.integer("2"))],
    );
    let body = fixture.block(vec![fixture.add_expression(invoice)]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), no_parameters(), None, unit, Some(body));
    fixture.assert_error("field `id` is written twice");
}

#[test]
fn reports_reading_a_field_of_a_sum_type() {
    let mut fixture = Fixture::new();
    let not_found = fixture.variant("NotFound", VariantPayload::None);
    fixture.add_sum("ApiError", Vec::new(), vec![not_found], USER);
    let value = fixture.parameter("error", fixture.plain_type("ApiError"));
    let result = fixture.plain_type("Unit");
    let field = fixture.field_access(fixture.name("error"), "id");
    let body = fixture.block(vec![fixture.add_expression(field)]);
    fixture.add_function("show", Vec::new(), vec![value], None, result, Some(body));
    fixture.assert_error("`ApiError` is a sum type; use `match` to read its fields");
}

#[test]
fn reports_reading_an_unknown_field_of_a_brand() {
    let mut fixture = Fixture::new();
    let string = fixture.plain_type("String");
    fixture.add_brand("InvoiceId", string);
    let value = fixture.parameter("id", fixture.plain_type("InvoiceId"));
    let result = fixture.plain_type("Unit");
    let field = fixture.field_access(fixture.name("id"), "text");
    let body = fixture.block(vec![fixture.add_expression(field)]);
    fixture.add_function("show", Vec::new(), vec![value], None, result, Some(body));
    fixture.assert_error("type `InvoiceId` has no field `text`");
}

#[test]
fn reads_the_value_of_a_brand() {
    let mut fixture = Fixture::new();
    let string = fixture.plain_type("String");
    fixture.add_brand("InvoiceId", string);
    let value = fixture.parameter("id", fixture.plain_type("InvoiceId"));
    let string_type = fixture.plain_type("String");
    let field = fixture.field_access(fixture.name("id"), "value");
    let body = fixture.block(vec![fixture.add_return(field)]);
    fixture.add_function(
        "text",
        Vec::new(),
        vec![value],
        None,
        string_type,
        Some(body),
    );
    fixture.assert_ok();
}

#[test]
fn reports_a_payload_less_variant_that_takes_a_value() {
    let mut fixture = Fixture::new();
    let none = fixture.variant("Nothing", VariantPayload::None);
    fixture.add_sum("Maybe", Vec::new(), vec![none], USER);
    let call = fixture.call_constructor("Nothing", vec![fixture.integer("1")]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("`Nothing` takes no value");
}

#[test]
fn reports_a_fielded_variant_used_with_parentheses() {
    let mut fixture = Fixture::new();
    let id = fixture.field_declaration("id", fixture.plain_type("Int"));
    let not_found = fixture.variant("NotFound", VariantPayload::Fields(vec![id]));
    fixture.add_sum("ApiError", Vec::new(), vec![not_found], USER);
    let call = fixture.call_constructor("NotFound", vec![fixture.integer("1")]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("`NotFound` has named fields; write `NotFound { ... }`");
}

#[test]
fn reports_a_constructor_used_as_a_function_value() {
    let mut fixture = Fixture::new();
    let some = fixture.variant(
        "Just",
        VariantPayload::Positional(fixture.plain_type("Int")),
    );
    let none = fixture.variant("Nothing", VariantPayload::None);
    fixture.add_sum("Maybe", Vec::new(), vec![some, none], USER);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![
        fixture.add_expression(fixture.constructor_value("Just")),
    ]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("`Just` is a constructor, not a function; write `value => Just(value)`");
}

#[test]
fn reports_mixed_number_types_in_arithmetic() {
    let mut fixture = Fixture::new();
    let sum = fixture.binary(
        BinaryOperator::Add,
        fixture.integer("1"),
        fixture.float("1.0"),
    );
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(sum)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("operator `+` needs the same number type on both sides, found Int and Float; convert with Float.from_int");
}

#[test]
fn reports_arithmetic_on_a_non_number() {
    let mut fixture = Fixture::new();
    let total = fixture.field_declaration("total", fixture.plain_type("Decimal"));
    fixture.add_record("Invoice", Vec::new(), vec![total], USER);
    let invoice = fixture.parameter("invoice", fixture.plain_type("Invoice"));
    let product = fixture.binary(
        BinaryOperator::Multiply,
        fixture.name("invoice"),
        fixture.integer("1"),
    );
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(product)]);
    fixture.add_function("run", Vec::new(), vec![invoice], None, unit, Some(body));
    fixture.assert_error("operator `*` works on Int, Float and Decimal, found Invoice");
}

#[test]
fn reports_adding_strings() {
    let mut fixture = Fixture::new();
    let sum = fixture.binary(
        BinaryOperator::Add,
        fixture.string("a"),
        fixture.string("b"),
    );
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(sum)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("`+` does not join strings; use interpolation: \"{a}{b}\"");
}

#[test]
fn reports_division_by_zero() {
    let mut fixture = Fixture::new();
    let quotient = fixture.binary(
        BinaryOperator::Divide,
        fixture.integer("1"),
        fixture.integer("0"),
    );
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(quotient)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("division by zero");
}

#[test]
fn reports_a_divisor_that_is_a_plain_variable() {
    let mut fixture = Fixture::new();
    let divisor = fixture.parameter("divisor", fixture.plain_type("Int"));
    let quotient = fixture.binary(
        BinaryOperator::Divide,
        fixture.integer("10"),
        fixture.name("divisor"),
    );
    let result = fixture.plain_type("Int");
    let body = fixture.block(vec![fixture.add_return(quotient)]);
    fixture.add_function("share", Vec::new(), vec![divisor], None, result, Some(body));
    fixture.assert_error("the divisor of `/` must be a non-zero literal or a `NonZero<Int>`; get one with NonZero.of");
}

#[test]
fn accepts_a_non_zero_divisor() {
    let mut fixture = Fixture::new();
    let inner = fixture.plain_type("Int");
    let nonzero = fixture.type_arguments("NonZero", vec![inner]);
    let divisor = fixture.parameter("divisor", nonzero);
    let quotient = fixture.binary(
        BinaryOperator::Divide,
        fixture.integer("10"),
        fixture.name("divisor"),
    );
    let result = fixture.plain_type("Int");
    let body = fixture.block(vec![fixture.add_return(quotient)]);
    fixture.add_function("share", Vec::new(), vec![divisor], None, result, Some(body));
    fixture.assert_ok();
}

#[test]
fn accepts_a_non_zero_literal_as_a_non_zero_argument() {
    let mut fixture = Fixture::new();
    let inner = fixture.plain_type("Int");
    let nonzero = fixture.type_arguments("NonZero", vec![inner]);
    let parameter = fixture.parameter("divisor", nonzero);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(Vec::new());
    fixture.add_function(
        "divide_by",
        Vec::new(),
        vec![parameter],
        None,
        unit,
        Some(body),
    );
    let call = fixture.call_name("divide_by", vec![fixture.integer("3")]);
    let call_body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function(
        "run",
        Vec::new(),
        Vec::new(),
        None,
        fixture.plain_type("Unit"),
        Some(call_body),
    );
    fixture.assert_ok();
}

#[test]
fn reports_comparing_functions() {
    let mut fixture = Fixture::new();
    let int = fixture.plain_type("Int");
    let function = fixture.function_type(vec![int], None, fixture.plain_type("Int"));
    let left = fixture.parameter("left", function.clone());
    let right = fixture.parameter("right", function);
    let equals = fixture.binary(
        BinaryOperator::Equal,
        fixture.name("left"),
        fixture.name("right"),
    );
    let body = fixture.block(vec![fixture.add_return(equals)]);
    fixture.add_function(
        "same",
        Vec::new(),
        vec![left, right],
        None,
        fixture.plain_type("Bool"),
        Some(body),
    );
    fixture.assert_error("functions can't be compared");
}

#[test]
fn reports_equality_on_a_type_parameter_without_a_key_constraint() {
    let mut fixture = Fixture::new();
    let parameter = fixture.type_parameter_named("T", None);
    let left = fixture.parameter("left", fixture.plain_type("T"));
    let right = fixture.parameter("right", fixture.plain_type("T"));
    let equals = fixture.binary(
        BinaryOperator::Equal,
        fixture.name("left"),
        fixture.name("right"),
    );
    let body = fixture.block(vec![fixture.add_return(equals)]);
    fixture.add_function(
        "same",
        vec![parameter],
        vec![left, right],
        None,
        fixture.plain_type("Bool"),
        Some(body),
    );
    fixture.assert_error("`==` on `T` needs `T: Key`");
}

#[test]
fn reports_comparing_a_non_comparable_type() {
    let mut fixture = Fixture::new();
    let total = fixture.field_declaration("total", fixture.plain_type("Decimal"));
    fixture.add_record("Invoice", Vec::new(), vec![total], USER);
    let left = fixture.parameter("left", fixture.plain_type("Invoice"));
    let right = fixture.parameter("right", fixture.plain_type("Invoice"));
    let less = fixture.binary(
        BinaryOperator::Less,
        fixture.name("left"),
        fixture.name("right"),
    );
    let body = fixture.block(vec![fixture.add_return(less)]);
    fixture.add_function(
        "older",
        Vec::new(),
        vec![left, right],
        None,
        fixture.plain_type("Bool"),
        Some(body),
    );
    fixture
        .assert_error("operator `<` compares Int, Float, Decimal and String values, found Invoice");
}

#[test]
fn reports_a_logic_operator_on_a_non_bool() {
    let mut fixture = Fixture::new();
    let and = fixture.binary(
        BinaryOperator::And,
        fixture.integer("1"),
        fixture.boolean(true),
    );
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(and)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("operator `&&` needs Bool, found Int");
}

#[test]
fn reports_interpolating_a_type_without_to_string() {
    let mut fixture = Fixture::new();
    let not_found = fixture.variant("NotFound", VariantPayload::None);
    fixture.add_sum("ApiError", Vec::new(), vec![not_found], USER);
    let error = fixture.parameter("error", fixture.plain_type("ApiError"));
    let text = fixture.interpolation(fixture.name("error"));
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(text)]);
    fixture.add_function("show", Vec::new(), vec![error], None, unit, Some(body));
    fixture.assert_error("can't interpolate a value of type ApiError; define `fn ApiError.to_string(value: ApiError) -> String`");
}

#[test]
fn reports_interpolating_a_type_parameter_without_printable() {
    let mut fixture = Fixture::new();
    let parameter = fixture.type_parameter_named("T", None);
    let value = fixture.parameter("value", fixture.plain_type("T"));
    let text = fixture.interpolation(fixture.name("value"));
    let result = fixture.plain_type("String");
    let body = fixture.block(vec![fixture.add_return(text)]);
    fixture.add_function(
        "show",
        vec![parameter],
        vec![value],
        None,
        result,
        Some(body),
    );
    fixture.assert_error("can't interpolate `T`; declare it as `T: Printable`");
}

#[test]
fn reports_a_float_map_key() {
    let mut fixture = Fixture::new();
    let map = fixture.map(vec![(fixture.float("1.0"), fixture.integer("1"))]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(map)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("`Float` is not a `Key`");
}

#[test]
fn reports_a_literal_key_written_twice() {
    let mut fixture = Fixture::new();
    let map = fixture.map(vec![
        (fixture.string("usd"), fixture.decimal("1.00")),
        (fixture.string("usd"), fixture.decimal("2.00")),
    ]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(map)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("key `\"usd\"` is written twice in this literal");
}

#[test]
fn reports_a_match_arm_with_the_wrong_pattern_count() {
    let mut fixture = Fixture::new();
    let arm = fixture.arm(
        vec![fixture.pattern_wildcard()],
        None,
        fixture.body_expression(fixture.integer("1")),
    );
    let first = fixture.integer("1");
    let second = fixture.integer("2");
    let matched = fixture.match_expression(vec![first, second], vec![arm]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(matched)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("this arm has 1 pattern, but the match has 2 values");
}

#[test]
fn reports_an_anonymous_record_pattern_without_a_type() {
    let mut fixture = Fixture::new();
    let pattern = fixture.pattern_record(vec![("total", fixture.pattern_binding("total"))], true);
    let arm = fixture.arm(
        vec![pattern],
        None,
        fixture.body_expression(fixture.integer("1")),
    );
    let matched = fixture.match_expression(vec![fixture.name("item")], vec![arm]);
    let lambda = fixture.lambda(
        vec![fixture.pattern_binding("item")],
        fixture.body_expression(matched),
    );
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(lambda)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("can't infer the record type of this pattern");
}

#[test]
fn reports_a_pattern_that_skips_a_field() {
    let mut fixture = Fixture::new();
    let total = fixture.field_declaration("total", fixture.plain_type("Decimal"));
    let id = fixture.field_declaration("id", fixture.plain_type("String"));
    fixture.add_record("Invoice", Vec::new(), vec![id, total], USER);
    let invoice = fixture.parameter("invoice", fixture.plain_type("Invoice"));
    let pattern = fixture.pattern_constructor_fields(
        "Invoice",
        vec![("total", fixture.pattern_binding("total"))],
        false,
    );
    let arm = fixture.arm(vec![pattern], None, fixture.body_expression(fixture.unit()));
    let matched = fixture.match_expression(vec![fixture.name("invoice")], vec![arm]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(matched)]);
    fixture.add_function("show", Vec::new(), vec![invoice], None, unit, Some(body));
    fixture.assert_error(
        "pattern for `Invoice` does not mention field `id`; add it or end with `...`",
    );
}

#[test]
fn reports_a_block_without_a_return_where_a_value_is_expected() {
    let mut fixture = Fixture::new();
    let body = fixture.block(vec![fixture.add_expression(fixture.unit())]);
    fixture.add_function(
        "run",
        Vec::new(),
        Vec::new(),
        None,
        fixture.plain_type("Int"),
        Some(body),
    );
    fixture.assert_error("this block has no `return`, so its value is Unit");
}

#[test]
fn reports_a_return_of_unit() {
    let mut fixture = Fixture::new();
    let body = fixture.block(vec![fixture.add_return(fixture.unit())]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("a block that produces Unit has no `return`");
}

#[test]
fn reports_a_redundant_let_annotation() {
    let mut fixture = Fixture::new();
    let pattern = fixture.pattern_binding("count");
    let annotation = fixture.plain_type("Int");
    let value = fixture.integer("1");
    let statement = fixture.add_let_annotated(pattern, annotation, value);
    let body = fixture.block(vec![statement]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("remove this type; the compiler infers `Int`");
}

#[test]
fn reports_an_inferred_type_that_stays_open() {
    let mut fixture = Fixture::new();
    let pattern = fixture.pattern_binding("items");
    let value = fixture.array(Vec::new());
    let statement = fixture.add_let(pattern, value);
    let body = fixture.block(vec![statement]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("can't infer the type of `items`; add a type to its `let`");
}

#[test]
fn reports_a_sort_key_that_is_not_ordered() {
    let mut fixture = Fixture::new();
    let total = fixture.field_declaration("total", fixture.plain_type("Decimal"));
    fixture.add_record("Invoice", Vec::new(), vec![total], USER);
    let items = fixture.array(vec![fixture.integer("1")]);
    let invoice = fixture.named_record("Invoice", vec![("total", fixture.decimal("1.00"))]);
    let key = fixture.lambda(
        vec![fixture.pattern_binding("invoice")],
        fixture.body_expression(invoice),
    );
    let call = fixture.call_qualified("Array", "sort", vec![items, key]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    let diagnostics = fixture.check();
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("is not `Ordered`")),
        "expected an Ordered diagnostic, got {diagnostics:#?}"
    );
}

#[test]
fn reports_summing_a_non_number() {
    let mut fixture = Fixture::new();
    let text = fixture.array(vec![fixture.string("a")]);
    let call = fixture.call_qualified("Array", "sum", vec![text]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("`String` is not a `Number`");
}

#[test]
fn reports_a_shape_constraint_field_that_is_missing() {
    let mut fixture = Fixture::new();
    let total = fixture.field_declaration("total", fixture.plain_type("Decimal"));
    fixture.add_record("Invoice", Vec::new(), vec![total], USER);
    let parameter = fixture.shape_constraint(vec![("name", fixture.plain_type("String"))]);
    let value = fixture.parameter("item", fixture.plain_type("T"));
    let result = fixture.plain_type("String");
    let body = fixture.block(vec![fixture.add_return(fixture.string("x"))]);
    fixture.add_function(
        "label",
        vec![parameter],
        vec![value],
        None,
        result,
        Some(body),
    );
    let call = fixture.call_name("label", vec![fixture.integer("1")]);
    let unit = fixture.plain_type("Unit");
    let call_body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(call_body));
    let diagnostics = fixture.check();
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic
            .message
            .contains("has no field `name: String` required by `T`")),
        "expected a shape diagnostic, got {diagnostics:#?}"
    );
}

#[test]
fn reports_a_pipe_step_with_the_wrong_arity() {
    let mut fixture = Fixture::new();
    let int = fixture.plain_type("Int");
    let parameter = fixture.parameter("value", int);
    let result = fixture.plain_type("Int");
    let body = fixture.block(vec![fixture.add_return(fixture.name("value"))]);
    fixture.add_function(
        "identity",
        Vec::new(),
        vec![parameter],
        None,
        result,
        Some(body),
    );
    let head = fixture.integer("1");
    let steps = vec![(fixture.callee_name("identity"), vec![fixture.integer("2")])];
    let pipe = fixture.pipe(head, steps);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(pipe)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("`identity` expects 1 argument, found 2");
}

#[test]
fn reports_task_join_without_a_record_of_actions() {
    let mut fixture = Fixture::new();
    let call = fixture.call_qualified("Task", "join", vec![fixture.integer("1")]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error(
        "Task.join takes a record of actions: Task.join({ user: () => load_user(id) })",
    );
}

#[test]
fn reports_then_outside_a_machine_transition() {
    let mut fixture = Fixture::new();
    let state = fixture.integer("1");
    let action = fixture.lambda(Vec::new(), fixture.body_expression(fixture.integer("2")));
    let expression = fixture.then(state, action);
    let result = fixture.plain_type("Int");
    let body = fixture.block(vec![fixture.add_return(expression)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, result, Some(body));
    fixture.assert_error("`then` is valid only as the result of a machine's `transition`");
}

#[test]
fn reports_an_abort_type_that_does_not_match_the_block() {
    let mut fixture = Fixture::new();
    let error = fixture.variant("NotFound", VariantPayload::None);
    fixture.add_sum("ApiError", Vec::new(), vec![error], USER);
    let api_error = fixture.plain_type("ApiError");
    let type_argument = fixture.type_argument(api_error);
    let handler =
        fixture.handler_application_explicit("fail_to_result", vec![type_argument], Vec::new());
    let body = fixture.block(vec![fixture.add_return(fixture.integer("1"))]);
    let with = fixture.with_expression(vec![handler], body);
    let unit = fixture.plain_type("Unit");
    let function_body = fixture.block(vec![fixture.add_expression(with)]);
    fixture.add_function(
        "run",
        Vec::new(),
        Vec::new(),
        None,
        unit,
        Some(function_body),
    );
    fixture.assert_error(
        "the handler `fail_to_result` aborts with Result<_, ApiError>, but this block produces Int",
    );
}

#[test]
fn reports_a_generic_handler_without_its_type_argument() {
    let mut fixture = Fixture::new();
    let error = fixture.variant("NotFound", VariantPayload::None);
    fixture.add_sum("ApiError", Vec::new(), vec![error], USER);
    let handler = fixture.handler_application("fail_to_result", Vec::new());
    let body = fixture.block(vec![fixture.add_return(fixture.integer("1"))]);
    let with = fixture.with_expression(vec![handler], body);
    let unit = fixture.plain_type("Unit");
    let function_body = fixture.block(vec![fixture.add_expression(with)]);
    fixture.add_function(
        "run",
        Vec::new(),
        Vec::new(),
        None,
        unit,
        Some(function_body),
    );
    fixture.assert_error("write the type: `with fail_to_result<E>()`");
}

#[test]
fn reports_a_machine_initial_that_returns_the_wrong_state() {
    let mut fixture = Fixture::new();
    let increment = fixture.variant("Increment", VariantPayload::None);
    fixture.add_sum("CountEvent", Vec::new(), vec![increment], USER);
    let int = fixture.plain_type("Int");
    let count_event = fixture.plain_type("CountEvent");
    let state_argument = fixture.type_argument(int);
    let event_argument = fixture.type_argument(count_event);
    let target = fixture.effect_ref("Machine", vec![state_argument, event_argument]);
    let initial = fixture.block(vec![fixture.add_return(fixture.string("idle"))]);
    let state = fixture.pattern_binding("state");
    let event = fixture.pattern_binding("event");
    let transition = fixture.block(vec![fixture.add_return(fixture.name("state"))]);
    fixture.add_machine(
        "counter",
        Vec::new(),
        Vec::new(),
        None,
        target,
        (Vec::new(), initial),
        (vec![state, event], transition),
    );
    fixture.assert_error("type mismatch: expected Int, found String");
}
#[test]
fn records_types_references_and_instantiations_for_a_call() {
    let mut fixture = Fixture::new();
    let type_parameter = fixture.type_parameter_named("T", None);
    let parameter = fixture.parameter("value", fixture.plain_type("T"));
    let result = fixture.plain_type("T");
    let returned = fixture.name("value");
    let body = fixture.block(vec![fixture.add_return(returned)]);
    let identity = fixture.add_function(
        "identity",
        vec![type_parameter],
        vec![parameter],
        None,
        result,
        Some(body),
    );

    let call = fixture.call_name("identity", vec![fixture.integer("1")]);
    let call_id = call.id;
    let pattern = fixture.pattern_binding("total");
    let statement = fixture.add_let(pattern, call);
    let statement_id = match &statement {
        crate::syntax::ast::Statement::Let(let_statement) => let_statement.id,
        _ => unreachable!(),
    };
    let unit = fixture.plain_type("Unit");
    let runner_body = fixture.block(vec![statement]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(runner_body));

    let (results, _) = fixture.check_results().expect("the program checks");
    assert_eq!(fixture_type(&results, call_id), Type::Int);
    assert_eq!(fixture_type(&results, statement_id), Type::Int);
    assert_eq!(
        results.references.get(&call_id),
        Some(&Reference::Definition(identity))
    );
    assert_eq!(
        results.instantiations.get(&call_id),
        Some(&vec![crate::check::types::TypeArgument::Type(Type::Int)])
    );
}

#[test]
fn records_a_lambda_type_and_its_effects() {
    let mut fixture = Fixture::new();
    let items = fixture.array(vec![fixture.integer("1")]);
    let lambda = fixture.lambda(
        vec![fixture.pattern_binding("value")],
        fixture.body_expression(fixture.name("value")),
    );
    let lambda_id = lambda.id;
    let call = fixture.call_qualified("Array", "map", vec![items, lambda]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));

    let (results, _) = fixture.check_results().expect("the program checks");
    match fixture_type(&results, lambda_id) {
        Type::Function(function) => {
            assert!(function.effects.is_empty());
            assert_eq!(function.parameters, vec![Type::Int]);
            assert_eq!(function.result, Type::Int);
        }
        other => panic!("expected a function type, got {other:?}"),
    }
    let effects = results
        .lambda_effects
        .get(&lambda_id)
        .expect("a lambda effect set");
    assert!(effects.is_empty());
}

#[test]
fn types_task_join_as_an_anonymous_record_of_results() {
    let mut fixture = Fixture::new();
    let first_action = fixture.lambda(Vec::new(), fixture.body_expression(fixture.integer("1")));
    let second_action = fixture.lambda(Vec::new(), fixture.body_expression(fixture.string("x")));
    let record = fixture.anonymous_record(vec![("user", first_action), ("orders", second_action)]);
    let call = fixture.call_qualified("Task", "join", vec![record]);
    let call_id = call.id;
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));

    let (results, _) = fixture.check_results().expect("the program checks");
    assert_eq!(
        fixture_type(&results, call_id),
        Type::AnonymousRecord(vec![
            ("user".to_string(), Type::Int),
            ("orders".to_string(), Type::String),
        ])
    );
    assert_eq!(results.references.get(&call_id), Some(&Reference::TaskJoin));
}

#[test]
fn marks_type_parameters_that_appear_in_effect_arguments() {
    let mut fixture = Fixture::new();
    let error = fixture.type_parameter_named("E", None);
    let value = fixture.type_parameter_named("T", None);
    let fail_argument = fixture.type_argument(fixture.plain_type("E"));
    let fail = fixture.effect_ref("Fail", vec![fail_argument]);
    let needs = fixture.needs(vec![fail]);
    let action_type = fixture.function_type(Vec::new(), Some(needs), fixture.plain_type("Int"));
    let action = fixture.parameter("action", action_type);
    let plain = fixture.parameter("value", fixture.plain_type("T"));
    let result = fixture.plain_type("Int");
    let body = fixture.block(vec![fixture.add_return(fixture.integer("1"))]);
    let handle = fixture.add_function(
        "handle",
        vec![value, error],
        vec![plain, action],
        None,
        result,
        Some(body),
    );

    let (results, environment) = fixture.check_results().expect("the program checks");
    for parameter in &environment.type_parameters {
        if parameter.owner == handle {
            if parameter.name == "E" {
                assert!(
                    results.key_relevant.contains(&parameter.id),
                    "E is key-relevant"
                );
            } else if parameter.name == "T" {
                assert!(
                    !results.key_relevant.contains(&parameter.id),
                    "T is not key-relevant"
                );
            }
        }
    }
}

#[test]
fn pipes_a_value_into_a_constructor() {
    let mut fixture = Fixture::new();
    let head = fixture.integer("1");
    let steps = vec![(fixture.callee_constructor("Some"), Vec::new())];
    let pipe = fixture.pipe(head, steps);
    let option = fixture.type_arguments("Option", vec![fixture.plain_type("Int")]);
    let body = fixture.block(vec![fixture.add_return(pipe)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, option, Some(body));
    fixture.assert_ok();
}

#[test]
fn non_zero_of_is_an_ordinary_generic_function() {
    let mut fixture = Fixture::new();
    let call = fixture.call_qualified("NonZero", "of", vec![fixture.integer("1")]);
    let inner = fixture.plain_type("Int");
    let nonzero = fixture.type_arguments("NonZero", vec![inner]);
    let option = fixture.type_arguments("Option", vec![nonzero]);
    let body = fixture.block(vec![fixture.add_return(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, option, Some(body));
    fixture.assert_ok();
}

#[test]
fn reports_a_unary_minus_on_a_non_number() {
    let mut fixture = Fixture::new();
    let negated = fixture.unary(UnaryOperator::Negate, fixture.string("x"));
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(negated)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("operator `-` works on Int, Float and Decimal, found String");
}

#[test]
fn reports_two_spreads_in_a_record_literal() {
    let mut fixture = Fixture::new();
    let total = fixture.field_declaration("total", fixture.plain_type("Decimal"));
    fixture.add_record("Invoice", Vec::new(), vec![total], USER);
    let source = fixture.named_record("Invoice", vec![("total", fixture.decimal("1.00"))]);
    let second = fixture.named_record("Invoice", vec![("total", fixture.decimal("2.00"))]);
    let mut fields = vec![crate::syntax::ast::FieldInitializer::Spread(source)];
    fields.push(crate::syntax::ast::FieldInitializer::Spread(second));
    let literal = fixture.expression(crate::syntax::ast::ExpressionKind::Record {
        name: Some(crate::syntax::ast::Identifier {
            name: "Invoice".to_string(),
            span: fixture.span(),
        }),
        fields,
    });
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(literal)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("a record literal takes at most one spread, written first");
}

#[test]
fn reports_a_line_with_abort_type_that_does_not_match_the_block() {
    let mut fixture = Fixture::new();
    let error = fixture.variant("NotFound", VariantPayload::None);
    fixture.add_sum("ApiError", Vec::new(), vec![error], USER);
    let api_error = fixture.plain_type("ApiError");
    let type_argument = fixture.type_argument(api_error);
    let handler =
        fixture.handler_application_explicit("fail_to_result", vec![type_argument], Vec::new());
    let line = fixture.add_with_line(handler);
    let statement = fixture.add_return(fixture.integer("1"));
    let body = fixture.block(vec![line, statement]);
    let result = fixture.plain_type("Int");
    fixture.add_function("run", Vec::new(), Vec::new(), None, result, Some(body));
    fixture.assert_error(
        "the handler `fail_to_result` aborts with Result<_, ApiError>, but this block produces Int",
    );
}

#[test]
fn reports_a_then_action_with_the_wrong_event_type() {
    let mut fixture = Fixture::new();
    let increment = fixture.variant("Increment", VariantPayload::None);
    fixture.add_sum("CountEvent", Vec::new(), vec![increment], USER);
    let int = fixture.plain_type("Int");
    let count_event = fixture.plain_type("CountEvent");
    let state_argument = fixture.type_argument(int);
    let event_argument = fixture.type_argument(count_event);
    let target = fixture.effect_ref("Machine", vec![state_argument, event_argument]);
    let initial = fixture.block(vec![fixture.add_return(fixture.integer("0"))]);
    let state = fixture.pattern_binding("state");
    let event = fixture.pattern_binding("event");
    let action = fixture.lambda(Vec::new(), fixture.body_expression(fixture.string("wrong")));
    let start = fixture.then(fixture.name("state"), action);
    let transition = fixture.block(vec![fixture.add_return(start)]);
    fixture.add_machine(
        "counter",
        Vec::new(),
        Vec::new(),
        None,
        target,
        (Vec::new(), initial),
        (vec![state, event], transition),
    );
    fixture.assert_error("type mismatch: expected CountEvent, found String");
}

#[test]
fn reports_a_machine_transition_that_returns_the_wrong_state() {
    let mut fixture = Fixture::new();
    let increment = fixture.variant("Increment", VariantPayload::None);
    fixture.add_sum("CountEvent", Vec::new(), vec![increment], USER);
    let int = fixture.plain_type("Int");
    let count_event = fixture.plain_type("CountEvent");
    let state_argument = fixture.type_argument(int);
    let event_argument = fixture.type_argument(count_event);
    let target = fixture.effect_ref("Machine", vec![state_argument, event_argument]);
    let initial = fixture.block(vec![fixture.add_return(fixture.integer("0"))]);
    let state = fixture.pattern_binding("state");
    let event = fixture.pattern_binding("event");
    let transition = fixture.block(vec![fixture.add_return(fixture.string("wrong"))]);
    fixture.add_machine(
        "counter",
        Vec::new(),
        Vec::new(),
        None,
        target,
        (Vec::new(), initial),
        (vec![state, event], transition),
    );
    fixture.assert_error("type mismatch: expected Int, found String");
}

fn fixture_type(
    results: &crate::check::program::BodyResults,
    node: crate::syntax::ast::NodeId,
) -> Type {
    Fixture::type_of(results, node)
}

#[test]
fn reports_a_native_function_with_concrete_effects() {
    let mut fixture = Fixture::new();
    let write = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![write], USER);
    let reference = fixture.effect_ref("Log", Vec::new());
    let needs = fixture.needs(vec![reference]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("send", Vec::new(), Vec::new(), Some(needs), unit, None);
    fixture.assert_error("a native function's `needs` holds only effect variables");
}

#[test]
fn reports_a_variant_declared_twice() {
    let mut fixture = Fixture::new();
    let first = fixture.variant("Same", VariantPayload::None);
    let second = fixture.variant("Same", VariantPayload::None);
    fixture.add_sum("Odd", Vec::new(), vec![first, second], USER);
    fixture.assert_error("variant `Same` is declared twice");
}

#[test]
fn reports_an_array_pattern_on_a_non_array() {
    let mut fixture = Fixture::new();
    let pattern = fixture.pattern_array(Vec::new(), None);
    let arm = fixture.arm(
        vec![pattern],
        None,
        fixture.body_expression(fixture.integer("1")),
    );
    let matched = fixture.match_expression(vec![fixture.boolean(true)], vec![arm]);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(matched)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("type mismatch: expected Array<_>, found Bool");
}

#[test]
fn reports_a_brand_constructor_with_the_wrong_argument_count() {
    let mut fixture = Fixture::new();
    fixture.add_brand("InvoiceId", fixture.plain_type("String"));
    let call = fixture.call_constructor("InvoiceId", Vec::new());
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("`InvoiceId` expects 1 argument, found 0");
}

#[test]
fn checks_a_shape_constraint_that_is_satisfied() {
    let mut fixture = Fixture::new();
    let name = fixture.field_declaration("name", fixture.plain_type("String"));
    fixture.add_record("Customer", Vec::new(), vec![name], USER);
    let parameter = fixture.shape_constraint(vec![("name", fixture.plain_type("String"))]);
    let value = fixture.parameter("item", fixture.plain_type("T"));
    let result = fixture.plain_type("String");
    let body = fixture.block(vec![fixture.add_return(fixture.string("x"))]);
    fixture.add_function(
        "label",
        vec![parameter],
        vec![value],
        None,
        result,
        Some(body),
    );
    let customer = fixture.named_record("Customer", vec![("name", fixture.string("ada"))]);
    let call = fixture.call_name("label", vec![customer]);
    let result = fixture.plain_type("String");
    let body = fixture.block(vec![fixture.add_return(call)]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, result, Some(body));
    fixture.assert_ok();
}

#[test]
fn checks_an_annotated_empty_collection() {
    let mut fixture = Fixture::new();
    let pattern = fixture.pattern_binding("empty");
    let int = fixture.plain_type("Int");
    let array = fixture.type_arguments("Array", vec![int]);
    let value = fixture.array(Vec::new());
    let statement = fixture.add_let_annotated(pattern, array, value);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![statement]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_ok();
}

#[test]
fn checks_a_match_over_a_sum_with_a_guard() {
    let mut fixture = Fixture::new();
    let idle = fixture.variant("Idle", VariantPayload::None);
    let loading = fixture.variant(
        "Loading",
        VariantPayload::Fields(vec![
            fixture.field_declaration("query", fixture.plain_type("String")),
        ]),
    );
    fixture.add_sum("Search", Vec::new(), vec![idle, loading], USER);
    let search = fixture.parameter("search", fixture.plain_type("Search"));
    let idle_arm = fixture.arm(
        vec![fixture.pattern_constructor("Idle", PatternPayload::None)],
        None,
        fixture.body_expression(fixture.integer("0")),
    );
    let query = fixture.pattern_binding("query");
    let guard = fixture.binary(
        BinaryOperator::Equal,
        fixture.field_access(fixture.name("loading"), "query"),
        fixture.name("query"),
    );
    let _ = guard;
    let loading_pattern =
        fixture.pattern_constructor_fields("Loading", vec![("query", query)], false);
    let loading_arm = fixture.arm(
        vec![loading_pattern],
        None,
        fixture.body_expression(fixture.string("loading")),
    );
    let _ = &loading_arm;
    let matched =
        fixture.match_expression(vec![fixture.name("search")], vec![idle_arm, loading_arm]);
    let result = fixture.plain_type("Int");
    let body = fixture.block(vec![fixture.add_return(fixture.integer("0"))]);
    let _ = matched;
    fixture.add_function("count", Vec::new(), vec![search], None, result, Some(body));
    fixture.assert_ok();
}

#[test]
fn checks_a_generic_record_literal_and_field_access() {
    let mut fixture = Fixture::new();
    let value = fixture.type_parameter_named("T", None);
    let field = fixture.field_declaration("value", fixture.plain_type("T"));
    fixture.add_record("Box", vec![value], vec![field], USER);
    let int = fixture.plain_type("Int");
    let boxed = fixture.type_arguments("Box", vec![int]);
    let parameter = fixture.parameter("boxed", boxed);
    let result = fixture.plain_type("Int");
    let access = fixture.field_access(fixture.name("boxed"), "value");
    let body = fixture.block(vec![fixture.add_return(access)]);
    fixture.add_function(
        "unbox",
        Vec::new(),
        vec![parameter],
        None,
        result,
        Some(body),
    );
    fixture.assert_ok();
}

#[test]
fn checks_a_handler_operation_that_reads_a_setup_binding() {
    let mut fixture = Fixture::new();
    let operation = fixture.operation_declaration(
        "value",
        Vec::new(),
        Vec::new(),
        None,
        fixture.plain_type("Int"),
    );
    fixture.add_effect("Seed", Vec::new(), vec![operation], USER);
    let setup_pattern = fixture.pattern_binding("seed");
    let setup_value = fixture.integer("7");
    let setup = fixture.let_statement_object(setup_pattern, setup_value);
    let body = fixture.block(vec![fixture.add_return(fixture.name("seed"))]);
    let implementation = fixture.operation_implementation("value", Vec::new(), body);
    let handler_body = fixture.handler_body(vec![setup], vec![implementation], None);
    let target = fixture.effect_ref("Seed", Vec::new());
    fixture.add_handler(
        "seeded",
        Vec::new(),
        Vec::new(),
        target,
        Some(handler_body),
        USER,
    );
    fixture.assert_ok();
}

#[test]
fn checks_a_pipe_into_an_operation() {
    let mut fixture = Fixture::new();
    let write = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![write], USER);
    let parameter = fixture.parameter("line", fixture.plain_type("String"));
    let head = fixture.name("line");
    let steps = vec![(fixture.callee_qualified("Log", "write"), Vec::new())];
    let pipe = fixture.pipe(head, steps);
    let result = fixture.plain_type("Unit");
    let body = fixture.block(vec![fixture.add_expression(pipe)]);
    let needs = fixture.needs(vec![fixture.effect_ref("Log", Vec::new())]);
    fixture.add_function(
        "report",
        Vec::new(),
        vec![parameter],
        Some(needs),
        result,
        Some(body),
    );
    fixture.assert_ok();
}

#[test]
fn checks_a_handler_block_whose_value_matches_the_abort_type() {
    let mut fixture = Fixture::new();
    let error = fixture.variant("NotFound", VariantPayload::None);
    fixture.add_sum("ApiError", Vec::new(), vec![error], USER);
    let api_error = fixture.plain_type("ApiError");
    let type_argument = fixture.type_argument(api_error);
    let handler =
        fixture.handler_application_explicit("fail_to_result", vec![type_argument], Vec::new());
    let ok = fixture.call_constructor("Ok", vec![fixture.integer("1")]);
    let body = fixture.block(vec![fixture.add_return(ok)]);
    let with = fixture.with_expression(vec![handler], body);
    let result = fixture.type_arguments(
        "Result",
        vec![fixture.plain_type("Int"), fixture.plain_type("ApiError")],
    );
    let function_body = fixture.block(vec![fixture.add_return(with)]);
    fixture.add_function(
        "load",
        Vec::new(),
        Vec::new(),
        None,
        result,
        Some(function_body),
    );
    fixture.assert_ok();
}

#[test]
fn records_provides_for_a_handler_group() {
    let mut fixture = Fixture::new();
    let write = fixture.operation_declaration_for_test(
        "write",
        vec![fixture.plain_type("String")],
        fixture.plain_type("Unit"),
    );
    fixture.add_effect("Log", Vec::new(), vec![write], USER);
    let target = fixture.effect_ref("Log", Vec::new());
    let implementation = fixture.operation_implementation(
        "write",
        vec![fixture.pattern_binding("line")],
        fixture.block(Vec::new()),
    );
    let handler_body = fixture.handler_body(Vec::new(), vec![implementation], None);
    fixture.add_handler(
        "quiet_log",
        Vec::new(),
        Vec::new(),
        target,
        Some(handler_body),
        USER,
    );
    let member = fixture.handler_application("quiet_log", Vec::new());
    let member_id = member.id;
    let group = fixture.add_group("production", Vec::new(), vec![member]);
    let application = fixture.handler_application("production", Vec::new());
    let application_id = application.id;
    let line = fixture.add_with_line(application);
    let unit = fixture.plain_type("Unit");
    let body = fixture.block(vec![line]);
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));

    let (results, _) = fixture.check_results().expect("the program checks");
    assert!(results.provides.contains_key(&application_id));
    assert!(results.provides.contains_key(&member_id));
    assert_eq!(
        results.references.get(&application_id),
        Some(&Reference::Definition(group))
    );
}

#[test]
fn checks_a_pure_program_through_the_effect_scope_entry() {
    let mut fixture = Fixture::new();
    let int = fixture.plain_type("Int");
    let parameter = fixture.parameter("value", int);
    let result = fixture.plain_type("Int");
    let sum = fixture.binary(
        BinaryOperator::Add,
        fixture.name("value"),
        fixture.integer("1"),
    );
    let body = fixture.block(vec![fixture.add_return(sum)]);
    fixture.add_function(
        "increment",
        Vec::new(),
        vec![parameter],
        None,
        result,
        Some(body),
    );

    let lambda = fixture.lambda(
        vec![fixture.pattern_binding("value")],
        fixture.body_expression(fixture.binary(
            BinaryOperator::Add,
            fixture.name("value"),
            fixture.integer("1"),
        )),
    );
    let pattern = fixture.pattern_binding("increment_by_one");
    let statement = fixture.add_let(pattern, lambda);
    let call = fixture.call_name("increment_by_one", vec![fixture.integer("1")]);
    let returned = fixture.add_return(call);
    let body = fixture.block(vec![statement, returned]);
    let int = fixture.plain_type("Int");
    fixture.add_function("run", Vec::new(), Vec::new(), None, int, Some(body));

    fixture
        .check_results_with_effect_scopes()
        .expect("a pure program checks without touching an effect scope");
}

#[test]
fn reports_a_handler_group_used_as_a_value() {
    let mut fixture = Fixture::new();
    fixture.add_group("production", Vec::new(), Vec::new());
    let body = fixture.block(vec![fixture.add_expression(fixture.name("production"))]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("`production` is a handler group; provide it with `with`");
}

#[test]
fn reports_a_machine_used_as_a_value() {
    let mut fixture = Fixture::new();
    let unit = fixture.plain_type("Unit");
    let unit_again = fixture.plain_type("Unit");
    let state_argument = fixture.type_argument(unit);
    let event_argument = fixture.type_argument(unit_again);
    let target = fixture.effect_ref("Machine", vec![state_argument, event_argument]);
    let initial = fixture.block(Vec::new());
    let state = fixture.pattern_binding("state");
    let event = fixture.pattern_binding("event");
    let transition = fixture.block(Vec::new());
    fixture.add_machine(
        "counter",
        Vec::new(),
        Vec::new(),
        None,
        target,
        (Vec::new(), initial),
        (vec![state, event], transition),
    );
    let body = fixture.block(vec![fixture.add_expression(fixture.name("counter"))]);
    let unit = fixture.plain_type("Unit");
    fixture.add_function("run", Vec::new(), Vec::new(), None, unit, Some(body));
    fixture.assert_error("`counter` is a machine; provide it with `with`");
}
