use super::oracle::expect_app;

const ESCAPE: &str = "[capabilities.lambda.escape]";
const ESCAPE_CHECK: &str = "[capabilities.lambda.escape_check]";

const JOBS: &str =
    "type Job = {\n  run: () => Unit,\n};\n\ntype Check = {\n  applies: (Int) => Bool,\n};\n";

fn app(source: &str, expected: &[(&str, &str)]) {
    expect_app(&format!("{JOBS}\n{source}"), expected);
}

#[test]
fn a_function_value_that_is_stored_or_returned_uses_no_capabilities() {
    app(
        "needs Journal\nfn make_job() -> Job {\n  return Job { run: () => Journal.write(\"x\") };\n}",
        &[(ESCAPE, "() => Journal.write(\"x\")")],
    );
    app(
        "fn above(limit: Int) -> Check {\n  return Check { applies: (amount) => amount > limit };\n}",
        &[],
    );
    app(
        "fn make_jobs() -> Array<Job> {\n  return [Job { run: () => () }];\n}",
        &[],
    );
    app(
        "needs Journal\nfn make_jobs() -> Array<Job> {\n  let job = Job { run: () => Journal.write(\"x\") };\n  return [job];\n}",
        &[(ESCAPE, "() => Journal.write(\"x\")")],
    );
}

#[test]
fn a_parameter_of_function_type_can_be_called_and_passed_but_not_stored_or_returned() {
    app(
        "fn from_applies(applies: (Int) => Bool) -> Check {\n  return Check { applies };\n}",
        &[(ESCAPE_CHECK, "applies")],
    );
    app(
        "fn from_applies(applies: (Int) => Bool) -> Check {\n  return Check { applies: applies };\n}",
        &[(ESCAPE_CHECK, "applies")],
    );
    app(
        "fn wrap(check: (Int) => Bool) -> Check {\n  return Check { applies: (amount) => check(amount) };\n}",
        &[(ESCAPE_CHECK, "check")],
    );
    app(
        "fn matching(applies: (Int) => Bool) -> Bool {\n  return applies(1i);\n}\n\nfn forwarding(applies: (Int) => Bool) -> Bool {\n  return matching(applies);\n}",
        &[],
    );
}
