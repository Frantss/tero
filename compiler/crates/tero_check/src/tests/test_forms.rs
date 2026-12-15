use crate::capabilities::oracle::Fixture;

const NO_MATCH: &str = "[host.test.no_match]";

fn rules(source: &str) -> Vec<String> {
    Fixture::new(&[("app/example_test.tero", source)])
        .run(&[super::check])
        .into_iter()
        .map(|found| found.rule)
        .collect()
}

fn assert_rejected(source: &str) {
    assert_eq!(rules(source), vec![NO_MATCH.to_string()], "{source}");
}

fn assert_accepted(source: &str) {
    assert_eq!(rules(source), Vec::<String>::new(), "{source}");
}

#[test]
fn a_match_in_a_test_body_is_rejected() {
    assert_rejected(
        "test \"branches\" {\n  let value = match true {\n    true => 1i,\n    false => 2i,\n  };\n}\n",
    );
}

#[test]
fn a_match_nested_in_a_test_body_is_rejected() {
    assert_rejected(
        "test \"branches\" {\n  let value = 1i + (match true {\n    true => 1i,\n    false => 2i,\n  });\n}\n",
    );
    assert_rejected(
        "test \"branches\" {\n  let pick = (flag) => match flag {\n    true => 1i,\n    false => 2i,\n  };\n}\n",
    );
}

#[test]
fn a_match_in_an_integration_test_is_rejected() {
    assert_rejected(
        "integration test \"branches\" {\n  let value = match true {\n    true => 1i,\n    false => 2i,\n  };\n}\n",
    );
}

#[test]
fn a_match_in_a_suite_case_is_rejected() {
    assert_rejected(
        "suite Stages {\n  \"branches\" {\n    let value = match true {\n      true => 1i,\n      false => 2i,\n    };\n  }\n}\n",
    );
}

#[test]
fn a_match_in_a_helper_function_is_not_rejected() {
    assert_accepted(
        "fn classify(flag: Bool) -> Int {\n  return match flag {\n    true => 1i,\n    false => 2i,\n  };\n}\n\ntest \"uses a helper\" {\n  let value = classify(true);\n}\n",
    );
}

#[test]
fn a_test_without_a_match_is_not_rejected() {
    assert_accepted("test \"plain\" {\n  let value = 1i;\n}\n");
}
