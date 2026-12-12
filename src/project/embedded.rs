pub const LIBRARY: &[(&str, &str)] = &[
    (
        "std/core/mod.tero",
        include_str!("../../library/std/core/mod.tero"),
    ),
    (
        "std/core/types.tero",
        include_str!("../../library/std/core/types.tero"),
    ),
    (
        "std/core/fail.tero",
        include_str!("../../library/std/core/fail.tero"),
    ),
    (
        "std/core/array.tero",
        include_str!("../../library/std/core/array.tero"),
    ),
    (
        "std/core/map.tero",
        include_str!("../../library/std/core/map.tero"),
    ),
    (
        "std/core/set.tero",
        include_str!("../../library/std/core/set.tero"),
    ),
    (
        "std/core/numbers.tero",
        include_str!("../../library/std/core/numbers.tero"),
    ),
    (
        "std/core/string.tero",
        include_str!("../../library/std/core/string.tero"),
    ),
    (
        "std/task/mod.tero",
        include_str!("../../library/std/task/mod.tero"),
    ),
    (
        "std/task/task.tero",
        include_str!("../../library/std/task/task.tero"),
    ),
    (
        "std/machine/mod.tero",
        include_str!("../../library/std/machine/mod.tero"),
    ),
    (
        "std/machine/machine.tero",
        include_str!("../../library/std/machine/machine.tero"),
    ),
    (
        "std/generator/mod.tero",
        include_str!("../../library/std/generator/mod.tero"),
    ),
    (
        "std/generator/generator.tero",
        include_str!("../../library/std/generator/generator.tero"),
    ),
    (
        "std/order/mod.tero",
        include_str!("../../library/std/order/mod.tero"),
    ),
    (
        "std/order/order.tero",
        include_str!("../../library/std/order/order.tero"),
    ),
    (
        "std/time/mod.tero",
        include_str!("../../library/std/time/mod.tero"),
    ),
    (
        "std/time/time.tero",
        include_str!("../../library/std/time/time.tero"),
    ),
    (
        "host/console/mod.tero",
        include_str!("../../library/host/console/mod.tero"),
    ),
    (
        "host/console/console.tero",
        include_str!("../../library/host/console/console.tero"),
    ),
    (
        "host/clock/mod.tero",
        include_str!("../../library/host/clock/mod.tero"),
    ),
    (
        "host/clock/clock.tero",
        include_str!("../../library/host/clock/clock.tero"),
    ),
    (
        "host/fs/mod.tero",
        include_str!("../../library/host/fs/mod.tero"),
    ),
    (
        "host/fs/fs.tero",
        include_str!("../../library/host/fs/fs.tero"),
    ),
    (
        "host/http/mod.tero",
        include_str!("../../library/host/http/mod.tero"),
    ),
    (
        "host/http/http.tero",
        include_str!("../../library/host/http/http.tero"),
    ),
];

#[cfg(test)]
mod tests {
    use super::LIBRARY;
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    fn collect(directory: &Path, prefix: &str, files: &mut BTreeSet<String>) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            let relative = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if path.is_dir() {
                collect(&path, &relative, files);
            } else {
                files.insert(relative);
            }
        }
    }

    #[test]
    fn embedded_lists_every_library_file() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("library");
        let mut found = BTreeSet::new();
        collect(&root, "", &mut found);
        let embedded: BTreeSet<String> = LIBRARY.iter().map(|(path, _)| path.to_string()).collect();
        assert_eq!(embedded, found);
    }
}
