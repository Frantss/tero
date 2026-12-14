mod common;

#[test]
fn hello_breaks_no_rule() {
    let broken = common::broken_rules("hello");
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

#[test]
fn hello_has_exactly_the_three_files_of_the_walking_skeleton() {
    let files: Vec<String> = common::program("hello").files.into_keys().collect();
    assert_eq!(files, ["app/main.tero", "app/mod.tero", "project.tero"]);
}

#[test]
fn hello_prints_an_int_and_a_string_by_interpolation() {
    let main = &common::program("hello").files["app/main.tero"];
    assert!(main.contains("with native_console();"));
    assert!(main.contains("Console.print(\"{name} has {count} users\");"));
    assert!(main.contains("let count = 3i;"));
    assert!(main.contains("let name = \"Tero\";"));
}
