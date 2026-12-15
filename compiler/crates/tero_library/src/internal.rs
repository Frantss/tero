use crate::StdModule;

pub static INTERNAL_FUNCTIONS: &[(StdModule, &str)] = &[
    (StdModule::Prelude, "array_lesser"),
    (StdModule::Prelude, "array_greater"),
    (StdModule::Prelude, "array_map_loop"),
    (StdModule::Prelude, "array_map_indexed_loop"),
    (StdModule::Prelude, "array_filter_loop"),
    (StdModule::Prelude, "array_flatten_loop"),
    (StdModule::Prelude, "array_sort_merge"),
    (StdModule::Prelude, "array_partition_loop"),
    (StdModule::Prelude, "array_zip_with_loop"),
    (StdModule::Prelude, "result_all_loop"),
    (StdModule::Prelude, "map_insert_all"),
    (StdModule::Prelude, "map_filter_loop"),
    (StdModule::Prelude, "set_insert_all"),
    (StdModule::Prelude, "set_select_loop"),
];

pub fn is_internal(module: StdModule, name: &str) -> bool {
    INTERNAL_FUNCTIONS
        .iter()
        .any(|(owner, internal)| *owner == module && *internal == name)
}
