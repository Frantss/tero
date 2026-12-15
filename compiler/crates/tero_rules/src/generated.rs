use crate::{Kind, RuleInfo, Status};

pub const RULE_COUNT: usize = 995;

pub static RULES: [RuleInfo; RULE_COUNT] = [
    RuleInfo { id: "intro.principles.rank", status: Status::Approved, kind: Kind::Uncatalogued, section: "1.5 Principles" },
    RuleInfo { id: "notation.rule.id", status: Status::Approved, kind: Kind::Uncatalogued, section: "2.1 Rule IDs" },
    RuleInfo { id: "notation.wording", status: Status::Approved, kind: Kind::Uncatalogued, section: "2.2 Wording" },
    RuleInfo { id: "notation.status", status: Status::Approved, kind: Kind::Uncatalogued, section: "2.3 Status" },
    RuleInfo { id: "notation.grammar", status: Status::Approved, kind: Kind::Uncatalogued, section: "2.4 Grammar" },
    RuleInfo { id: "notation.examples", status: Status::Approved, kind: Kind::Uncatalogued, section: "2.5 Examples" },
    RuleInfo { id: "lexical.source.encoding", status: Status::Provisional, kind: Kind::CompileError, section: "3.1 Source files" },
    RuleInfo { id: "lexical.source.line_end", status: Status::Provisional, kind: Kind::CompileError, section: "3.1 Source files" },
    RuleInfo { id: "lexical.space.separator", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.2 Whitespace and line breaks" },
    RuleInfo { id: "lexical.space.line_break", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.2 Whitespace and line breaks" },
    RuleInfo { id: "lexical.space.indentation", status: Status::Draft, kind: Kind::Uncatalogued, section: "3.2 Whitespace and line breaks" },
    RuleInfo { id: "lexical.space.tab", status: Status::Provisional, kind: Kind::CompileError, section: "3.2 Whitespace and line breaks" },
    RuleInfo { id: "lexical.comment.line", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.3 Comments" },
    RuleInfo { id: "lexical.comment.no_block", status: Status::Approved, kind: Kind::CompileError, section: "3.3 Comments" },
    RuleInfo { id: "lexical.comment.no_doc", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.3 Comments" },
    RuleInfo { id: "lexical.comment.in_string", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.3 Comments" },
    RuleInfo { id: "lexical.name.forms", status: Status::Approved, kind: Kind::CompileError, section: "3.4 Names" },
    RuleInfo { id: "lexical.name.keyword", status: Status::Approved, kind: Kind::CompileError, section: "3.4 Names" },
    RuleInfo { id: "lexical.name.digits", status: Status::Provisional, kind: Kind::CompileError, section: "3.4 Names" },
    RuleInfo { id: "lexical.name.letters", status: Status::Provisional, kind: Kind::CompileError, section: "3.4 Names" },
    RuleInfo { id: "lexical.name.acronym", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.4 Names" },
    RuleInfo { id: "lexical.name.single_letter", status: Status::Draft, kind: Kind::Uncatalogued, section: "3.4 Names" },
    RuleInfo { id: "lexical.name.wildcard", status: Status::Draft, kind: Kind::CompileError, section: "3.4 Names" },
    RuleInfo { id: "lexical.bool.literal", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.5 Boolean and unit literals" },
    RuleInfo { id: "lexical.unit.literal", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.5 Boolean and unit literals" },
    RuleInfo { id: "lexical.number.suffix", status: Status::Approved, kind: Kind::CompileError, section: "3.6 Number literals" },
    RuleInfo { id: "lexical.number.grouping", status: Status::Approved, kind: Kind::CompileError, section: "3.6 Number literals" },
    RuleInfo { id: "lexical.number.no_space", status: Status::Draft, kind: Kind::CompileError, section: "3.6 Number literals" },
    RuleInfo { id: "lexical.number.fraction_form", status: Status::Provisional, kind: Kind::CompileError, section: "3.6 Number literals" },
    RuleInfo { id: "lexical.number.fraction_grouping", status: Status::Provisional, kind: Kind::CompileError, section: "3.6 Number literals" },
    RuleInfo { id: "lexical.number.leading_zero", status: Status::Provisional, kind: Kind::CompileError, section: "3.6 Number literals" },
    RuleInfo { id: "lexical.number.bases", status: Status::Provisional, kind: Kind::CompileError, section: "3.6 Number literals" },
    RuleInfo { id: "lexical.number.exponent", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.6 Number literals" },
    RuleInfo { id: "lexical.number.negative", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.6 Number literals" },
    RuleInfo { id: "lexical.number.range", status: Status::Provisional, kind: Kind::CompileError, section: "3.6 Number literals" },
    RuleInfo { id: "lexical.string.quotes", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.7 String literals" },
    RuleInfo { id: "lexical.string.one_line", status: Status::Approved, kind: Kind::CompileError, section: "3.7 String literals" },
    RuleInfo { id: "lexical.string.escapes", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.7 String literals" },
    RuleInfo { id: "lexical.string.escape_closed", status: Status::Draft, kind: Kind::CompileError, section: "3.7 String literals" },
    RuleInfo { id: "lexical.string.brace", status: Status::Draft, kind: Kind::CompileError, section: "3.7 String literals" },
    RuleInfo { id: "lexical.string.close_brace", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.7 String literals" },
    RuleInfo { id: "lexical.string.unicode_escape", status: Status::Provisional, kind: Kind::CompileError, section: "3.7 String literals" },
    RuleInfo { id: "lexical.multi_line.backtick", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.8 Multi-line string literals" },
    RuleInfo { id: "lexical.multi_line.span", status: Status::Approved, kind: Kind::CompileError, section: "3.8 Multi-line string literals" },
    RuleInfo { id: "lexical.multi_line.indent", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.8 Multi-line string literals" },
    RuleInfo { id: "lexical.multi_line.interpolation", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.8 Multi-line string literals" },
    RuleInfo { id: "lexical.multi_line.edges", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.8 Multi-line string literals" },
    RuleInfo { id: "lexical.multi_line.blank_lines", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.8 Multi-line string literals" },
    RuleInfo { id: "lexical.multi_line.escapes", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.8 Multi-line string literals" },
    RuleInfo { id: "lexical.multi_line.mixed_indent", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.8 Multi-line string literals" },
    RuleInfo { id: "lexical.interpolation.form", status: Status::Approved, kind: Kind::CompileError, section: "3.9 Interpolation" },
    RuleInfo { id: "lexical.interpolation.printable", status: Status::Approved, kind: Kind::CompileError, section: "3.9 Interpolation" },
    RuleInfo { id: "lexical.interpolation.not_printable", status: Status::Provisional, kind: Kind::CompileError, section: "3.9 Interpolation" },
    RuleInfo { id: "lexical.interpolation.text", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.9 Interpolation" },
    RuleInfo { id: "lexical.interpolation.spacing", status: Status::Provisional, kind: Kind::CompileError, section: "3.9 Interpolation" },
    RuleInfo { id: "lexical.token.list", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.10 Operators and punctuation" },
    RuleInfo { id: "lexical.token.words", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.10 Operators and punctuation" },
    RuleInfo { id: "lexical.token.longest", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.10 Operators and punctuation" },
    RuleInfo { id: "lexical.token.hash", status: Status::Provisional, kind: Kind::CompileError, section: "3.10 Operators and punctuation" },
    RuleInfo { id: "lexical.token.angle", status: Status::Provisional, kind: Kind::CompileError, section: "3.10 Operators and punctuation" },
    RuleInfo { id: "lexical.end.semicolon", status: Status::Approved, kind: Kind::CompileError, section: "3.11 Terminators" },
    RuleInfo { id: "lexical.end.block_declaration", status: Status::Approved, kind: Kind::CompileError, section: "3.11 Terminators" },
    RuleInfo { id: "lexical.end.test_declaration", status: Status::Provisional, kind: Kind::CompileError, section: "3.11 Terminators" },
    RuleInfo { id: "lexical.end.semicolon_declaration", status: Status::Approved, kind: Kind::CompileError, section: "3.11 Terminators" },
    RuleInfo { id: "lexical.end.signature_lines", status: Status::Approved, kind: Kind::CompileError, section: "3.11 Terminators" },
    RuleInfo { id: "lexical.comma.multi_line", status: Status::Approved, kind: Kind::CompileError, section: "3.12 Comma-separated lists" },
    RuleInfo { id: "lexical.comma.one_line", status: Status::Approved, kind: Kind::CompileError, section: "3.12 Comma-separated lists" },
    RuleInfo { id: "lexical.comma.breaking", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.12 Comma-separated lists" },
    RuleInfo { id: "lexical.time.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "3.13 Time literals" },
    RuleInfo { id: "lexical.time.checked", status: Status::Approved, kind: Kind::CompileError, section: "3.13 Time literals" },
    RuleInfo { id: "lexical.time.no_zoned", status: Status::Approved, kind: Kind::CompileError, section: "3.13 Time literals" },
    RuleInfo { id: "lexical.time.fraction", status: Status::Draft, kind: Kind::CompileError, section: "3.13 Time literals" },
    RuleInfo { id: "lexical.time.extended_year", status: Status::Provisional, kind: Kind::Uncatalogued, section: "3.13 Time literals" },
    RuleInfo { id: "lexical.time.forms_only", status: Status::Draft, kind: Kind::CompileError, section: "3.13 Time literals" },
    RuleInfo { id: "lexical.time.at_digit", status: Status::Draft, kind: Kind::CompileError, section: "3.13 Time literals" },
    RuleInfo { id: "modules.module.folder", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.1 Modules and files" },
    RuleInfo { id: "modules.module.shared", status: Status::Approved, kind: Kind::CompileError, section: "4.1 Modules and files" },
    RuleInfo { id: "modules.module.order", status: Status::Draft, kind: Kind::Uncatalogued, section: "4.1 Modules and files" },
    RuleInfo { id: "modules.module.unique", status: Status::Draft, kind: Kind::CompileError, section: "4.1 Modules and files" },
    RuleInfo { id: "modules.file.name", status: Status::Approved, kind: Kind::CompileError, section: "4.1 Modules and files" },
    RuleInfo { id: "modules.file.not_in_path", status: Status::Approved, kind: Kind::CompileError, section: "4.1 Modules and files" },
    RuleInfo { id: "modules.file.build", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.1 Modules and files" },
    RuleInfo { id: "modules.module.empty_folder", status: Status::Provisional, kind: Kind::Uncatalogued, section: "4.1 Modules and files" },
    RuleInfo { id: "modules.module.gap", status: Status::Draft, kind: Kind::CompileError, section: "4.1 Modules and files" },
    RuleInfo { id: "modules.module.root", status: Status::Provisional, kind: Kind::CompileError, section: "4.1 Modules and files" },
    RuleInfo { id: "modules.import.top", status: Status::Approved, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.import.one_module", status: Status::Approved, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.import.by_name", status: Status::Approved, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.import.rename", status: Status::Approved, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.import.type_namespace", status: Status::Approved, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.import.free", status: Status::Approved, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.import.member", status: Status::Draft, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.import.collision_kind", status: Status::Provisional, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.import.collision_which", status: Status::Provisional, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.import.repeat", status: Status::Provisional, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.import.unused", status: Status::Provisional, kind: Kind::CompileError, section: "4.2 Imports" },
    RuleInfo { id: "modules.path.string", status: Status::Approved, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.plain", status: Status::Draft, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.project", status: Status::Approved, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.package", status: Status::Approved, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.project_file", status: Status::Approved, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.project_reserved", status: Status::Draft, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.standard", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.tero_reserved", status: Status::Draft, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.folder_case", status: Status::Draft, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.unknown", status: Status::Draft, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.package_root", status: Status::Draft, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.path.relative", status: Status::Provisional, kind: Kind::CompileError, section: "4.3 Module paths" },
    RuleInfo { id: "modules.cycle.none", status: Status::Approved, kind: Kind::CompileError, section: "4.4 Import cycles" },
    RuleInfo { id: "modules.visible.internal", status: Status::Approved, kind: Kind::CompileError, section: "4.5 Visibility and exports" },
    RuleInfo { id: "modules.visible.near", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.5 Visibility and exports" },
    RuleInfo { id: "modules.visible.export", status: Status::Approved, kind: Kind::CompileError, section: "4.5 Visibility and exports" },
    RuleInfo { id: "modules.visible.chain", status: Status::Draft, kind: Kind::Uncatalogued, section: "4.5 Visibility and exports" },
    RuleInfo { id: "modules.visible.ancestor", status: Status::Draft, kind: Kind::CompileError, section: "4.5 Visibility and exports" },
    RuleInfo { id: "modules.visible.package", status: Status::Draft, kind: Kind::Uncatalogued, section: "4.5 Visibility and exports" },
    RuleInfo { id: "modules.visible.declarations", status: Status::Draft, kind: Kind::Uncatalogued, section: "4.5 Visibility and exports" },
    RuleInfo { id: "modules.export.children", status: Status::Approved, kind: Kind::CompileError, section: "4.5 Visibility and exports" },
    RuleInfo { id: "modules.export.path", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.5 Visibility and exports" },
    RuleInfo { id: "modules.export.no_names", status: Status::Approved, kind: Kind::CompileError, section: "4.5 Visibility and exports" },
    RuleInfo { id: "modules.project.file", status: Status::Approved, kind: Kind::CompileError, section: "Both files" },
    RuleInfo { id: "modules.project.root", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Both files" },
    RuleInfo { id: "modules.mod.file", status: Status::Approved, kind: Kind::Uncatalogued, section: "Both files" },
    RuleInfo { id: "modules.build.form", status: Status::Approved, kind: Kind::CompileError, section: "Both files" },
    RuleInfo { id: "modules.build.literal", status: Status::Approved, kind: Kind::CompileError, section: "Both files" },
    RuleInfo { id: "modules.build.no_run", status: Status::Approved, kind: Kind::Uncatalogued, section: "Both files" },
    RuleInfo { id: "modules.build.other", status: Status::Approved, kind: Kind::CompileError, section: "Both files" },
    RuleInfo { id: "modules.build.imports", status: Status::Draft, kind: Kind::CompileError, section: "Both files" },
    RuleInfo { id: "modules.build.apart", status: Status::Draft, kind: Kind::CompileError, section: "Both files" },
    RuleInfo { id: "modules.project.type", status: Status::Approved, kind: Kind::Uncatalogued, section: "The project file" },
    RuleInfo { id: "modules.project.layer_type", status: Status::Approved, kind: Kind::CompileError, section: "The project file" },
    RuleInfo { id: "modules.project.layer_variants", status: Status::Draft, kind: Kind::CompileError, section: "The project file" },
    RuleInfo { id: "modules.project.import", status: Status::Approved, kind: Kind::Uncatalogued, section: "The project file" },
    RuleInfo { id: "modules.project.packages", status: Status::Approved, kind: Kind::CompileError, section: "The project file" },
    RuleInfo { id: "modules.project.exact", status: Status::Approved, kind: Kind::CompileError, section: "The project file" },
    RuleInfo { id: "modules.project.package_unique", status: Status::Draft, kind: Kind::CompileError, section: "The project file" },
    RuleInfo { id: "modules.project.version_form", status: Status::Open, kind: Kind::Uncatalogued, section: "The project file" },
    RuleInfo { id: "modules.project.source", status: Status::Open, kind: Kind::Uncatalogued, section: "The project file" },
    RuleInfo { id: "modules.project.name_use", status: Status::Open, kind: Kind::Uncatalogued, section: "The project file" },
    RuleInfo { id: "modules.project.transitive", status: Status::Open, kind: Kind::Uncatalogued, section: "The project file" },
    RuleInfo { id: "modules.mod.type", status: Status::Approved, kind: Kind::Uncatalogued, section: "Module files" },
    RuleInfo { id: "modules.mod.missing", status: Status::Approved, kind: Kind::Uncatalogued, section: "Module files" },
    RuleInfo { id: "modules.mod.top_level", status: Status::Provisional, kind: Kind::CompileError, section: "Module files" },
    RuleInfo { id: "modules.layer.order", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.7 Layers and uses" },
    RuleInfo { id: "modules.layer.of_module", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.7 Layers and uses" },
    RuleInfo { id: "modules.uses.list", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.7 Layers and uses" },
    RuleInfo { id: "modules.uses.check", status: Status::Approved, kind: Kind::CompileError, section: "4.7 Layers and uses" },
    RuleInfo { id: "modules.uses.import", status: Status::Approved, kind: Kind::CompileError, section: "4.7 Layers and uses" },
    RuleInfo { id: "modules.layer.downward", status: Status::Approved, kind: Kind::CompileError, section: "4.7 Layers and uses" },
    RuleInfo { id: "modules.uses.covers", status: Status::Draft, kind: Kind::Uncatalogued, section: "4.7 Layers and uses" },
    RuleInfo { id: "modules.uses.own", status: Status::Draft, kind: Kind::Uncatalogued, section: "4.7 Layers and uses" },
    RuleInfo { id: "modules.layer.packages", status: Status::Draft, kind: Kind::Uncatalogued, section: "4.7 Layers and uses" },
    RuleInfo { id: "modules.program.whole", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.8 Whole-program compilation" },
    RuleInfo { id: "modules.program.specialise", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.8 Whole-program compilation" },
    RuleInfo { id: "modules.program.drop_unused", status: Status::Approved, kind: Kind::Uncatalogued, section: "4.8 Whole-program compilation" },
    RuleInfo { id: "names.case.snake", status: Status::Approved, kind: Kind::CompileError, section: "5.1 The case of names" },
    RuleInfo { id: "names.case.pascal", status: Status::Approved, kind: Kind::CompileError, section: "5.1 The case of names" },
    RuleInfo { id: "names.case.productions", status: Status::Approved, kind: Kind::Uncatalogued, section: "5.1 The case of names" },
    RuleInfo { id: "names.case.enforced", status: Status::Approved, kind: Kind::CompileError, section: "5.1 The case of names" },
    RuleInfo { id: "names.case.state", status: Status::Draft, kind: Kind::CompileError, section: "5.1 The case of names" },
    RuleInfo { id: "names.case.type_parameter", status: Status::Draft, kind: Kind::CompileError, section: "5.1 The case of names" },
    RuleInfo { id: "names.case.project", status: Status::Open, kind: Kind::Uncatalogued, section: "5.1 The case of names" },
    RuleInfo { id: "names.case.layer", status: Status::Draft, kind: Kind::Uncatalogued, section: "5.1 The case of names" },
    RuleInfo { id: "names.case.package", status: Status::Draft, kind: Kind::Uncatalogued, section: "5.1 The case of names" },
    RuleInfo { id: "names.space.by_case", status: Status::Draft, kind: Kind::Uncatalogued, section: "5.2 Namespaces" },
    RuleInfo { id: "names.space.pascal_top", status: Status::Draft, kind: Kind::CompileError, section: "5.2 Namespaces" },
    RuleInfo { id: "names.space.snake_top", status: Status::Draft, kind: Kind::CompileError, section: "5.2 Namespaces" },
    RuleInfo { id: "names.space.members", status: Status::Approved, kind: Kind::Uncatalogued, section: "5.2 Namespaces" },
    RuleInfo { id: "names.space.member_unique", status: Status::Draft, kind: Kind::CompileError, section: "5.2 Namespaces" },
    RuleInfo { id: "names.scope.module", status: Status::Approved, kind: Kind::Uncatalogued, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.module_order", status: Status::Draft, kind: Kind::Uncatalogued, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.unknown", status: Status::Provisional, kind: Kind::CompileError, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.import_file", status: Status::Provisional, kind: Kind::CompileError, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.parameter", status: Status::Draft, kind: Kind::Uncatalogued, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.let", status: Status::Provisional, kind: Kind::CompileError, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.block", status: Status::Draft, kind: Kind::CompileError, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.arm", status: Status::Draft, kind: Kind::CompileError, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.function_value", status: Status::Approved, kind: Kind::CompileError, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.handler_setup", status: Status::Approved, kind: Kind::Uncatalogued, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.handler_parameter", status: Status::Provisional, kind: Kind::Uncatalogued, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.machine_parameter", status: Status::Approved, kind: Kind::CompileError, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.machine_context", status: Status::Approved, kind: Kind::Uncatalogued, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.state_field", status: Status::Approved, kind: Kind::Uncatalogued, section: "5.4 Scopes" },
    RuleInfo { id: "names.scope.state_name", status: Status::Approved, kind: Kind::CompileError, section: "5.4 Scopes" },
    RuleInfo { id: "names.shadow.none", status: Status::Approved, kind: Kind::CompileError, section: "5.5 No shadowing" },
    RuleInfo { id: "names.shadow.function_value", status: Status::Draft, kind: Kind::CompileError, section: "5.5 No shadowing" },
    RuleInfo { id: "names.shadow.top_level", status: Status::Provisional, kind: Kind::CompileError, section: "5.5 No shadowing" },
    RuleInfo { id: "names.shadow.arms", status: Status::Provisional, kind: Kind::Uncatalogued, section: "5.5 No shadowing" },
    RuleInfo { id: "names.unused.binding", status: Status::Approved, kind: Kind::CompileError, section: "5.6 Unused names" },
    RuleInfo { id: "names.unused.parameter", status: Status::Provisional, kind: Kind::CompileError, section: "5.6 Unused names" },
    RuleInfo { id: "names.unused.top_level", status: Status::Open, kind: Kind::Uncatalogued, section: "5.6 Unused names" },
    RuleInfo { id: "names.keyword.list", status: Status::Approved, kind: Kind::Uncatalogued, section: "5.7 Keywords" },
    RuleInfo { id: "names.keyword.else_for", status: Status::Provisional, kind: Kind::Uncatalogued, section: "5.7 Keywords" },
    RuleInfo { id: "names.keyword.reserved", status: Status::Draft, kind: Kind::CompileError, section: "5.7 Keywords" },
    RuleInfo { id: "names.keyword.after_dot", status: Status::Provisional, kind: Kind::CompileError, section: "5.7 Keywords" },
    RuleInfo { id: "names.keyword.contextual", status: Status::Approved, kind: Kind::Uncatalogued, section: "5.8 Contextual keywords" },
    RuleInfo { id: "names.keyword.contextual_outside", status: Status::Approved, kind: Kind::Uncatalogued, section: "5.8 Contextual keywords" },
    RuleInfo { id: "names.keyword.contextual_inside", status: Status::Approved, kind: Kind::CompileError, section: "5.8 Contextual keywords" },
    RuleInfo { id: "names.keyword.contextual_field", status: Status::Provisional, kind: Kind::Uncatalogued, section: "5.8 Contextual keywords" },
    RuleInfo { id: "names.keyword.test_files", status: Status::Provisional, kind: Kind::CompileError, section: "5.8 Contextual keywords" },
    RuleInfo { id: "names.keyword.build_files", status: Status::Provisional, kind: Kind::CompileError, section: "5.8 Contextual keywords" },
    RuleInfo { id: "types.static.checked", status: Status::Approved, kind: Kind::CompileError, section: "6.1 Type system basics" },
    RuleInfo { id: "types.static.erased", status: Status::Approved, kind: Kind::CompileError, section: "6.1 Type system basics" },
    RuleInfo { id: "types.value.immutable", status: Status::Approved, kind: Kind::CompileError, section: "6.1 Type system basics" },
    RuleInfo { id: "types.nominal", status: Status::Approved, kind: Kind::CompileError, section: "6.1 Type system basics" },
    RuleInfo { id: "types.conversion.none", status: Status::Approved, kind: Kind::CompileError, section: "6.1 Type system basics" },
    RuleInfo { id: "types.subtype.none", status: Status::Draft, kind: Kind::CompileError, section: "6.1 Type system basics" },
    RuleInfo { id: "types.null.none", status: Status::Approved, kind: Kind::CompileError, section: "6.1 Type system basics" },
    RuleInfo { id: "types.infer.body", status: Status::Approved, kind: Kind::CompileError, section: "6.1 Type system basics" },
    RuleInfo { id: "types.infer.unresolved", status: Status::Draft, kind: Kind::CompileError, section: "6.1 Type system basics" },
    RuleInfo { id: "types.primitive.set", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.2 Primitive types" },
    RuleInfo { id: "types.int.range", status: Status::Approved, kind: Kind::Defect, section: "6.2 Primitive types" },
    RuleInfo { id: "types.float.ieee", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.2 Primitive types" },
    RuleInfo { id: "types.decimal.exact", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.2 Primitive types" },
    RuleInfo { id: "types.decimal.precision", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.2 Primitive types" },
    RuleInfo { id: "types.string.utf8", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.2 Primitive types" },
    RuleInfo { id: "types.unit", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.2 Primitive types" },
    RuleInfo { id: "types.never", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.2 Primitive types" },
    RuleInfo { id: "types.prelude.time", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.2 Primitive types" },
    RuleInfo { id: "types.literal.type", status: Status::Approved, kind: Kind::CompileError, section: "6.3 Literals" },
    RuleInfo { id: "types.literal.int.fraction", status: Status::Draft, kind: Kind::CompileError, section: "6.3 Literals" },
    RuleInfo { id: "types.decl.form", status: Status::Approved, kind: Kind::CompileError, section: "6.4 Type declarations and type expressions" },
    RuleInfo { id: "types.alias.none", status: Status::Approved, kind: Kind::CompileError, section: "6.4 Type declarations and type expressions" },
    RuleInfo { id: "types.decl.recursive", status: Status::Provisional, kind: Kind::CompileError, section: "6.4 Type declarations and type expressions" },
    RuleInfo { id: "types.decl.recursive_sum", status: Status::Provisional, kind: Kind::Uncatalogued, section: "6.4 Type declarations and type expressions" },
    RuleInfo { id: "types.record.fields", status: Status::Approved, kind: Kind::CompileError, section: "6.5 Records" },
    RuleInfo { id: "types.record.build", status: Status::Approved, kind: Kind::CompileError, section: "6.5 Records" },
    RuleInfo { id: "types.record.shorthand", status: Status::Approved, kind: Kind::CompileError, section: "6.5 Records" },
    RuleInfo { id: "types.record.complete", status: Status::Draft, kind: Kind::CompileError, section: "6.5 Records" },
    RuleInfo { id: "types.record.field.duplicate", status: Status::Draft, kind: Kind::CompileError, section: "6.5 Records" },
    RuleInfo { id: "types.record.spread", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.5 Records" },
    RuleInfo { id: "types.record.spread.type", status: Status::Draft, kind: Kind::CompileError, section: "6.5 Records" },
    RuleInfo { id: "types.record.spread.form", status: Status::Provisional, kind: Kind::CompileError, section: "6.5 Records" },
    RuleInfo { id: "types.record.read", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.5 Records" },
    RuleInfo { id: "types.record.empty", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.5 Records" },
    RuleInfo { id: "types.tuple.none", status: Status::Approved, kind: Kind::CompileError, section: "6.5 Records" },
    RuleInfo { id: "types.sum.form", status: Status::Approved, kind: Kind::CompileError, section: "6.6 Sum types" },
    RuleInfo { id: "types.sum.value", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.6 Sum types" },
    RuleInfo { id: "types.sum.variant.notype", status: Status::Draft, kind: Kind::CompileError, section: "6.6 Sum types" },
    RuleInfo { id: "types.sum.variant.empty", status: Status::Provisional, kind: Kind::CompileError, section: "6.6 Sum types" },
    RuleInfo { id: "types.variant.qualified", status: Status::Approved, kind: Kind::CompileError, section: "6.7 Qualified variants" },
    RuleInfo { id: "types.variant.nofields", status: Status::Approved, kind: Kind::CompileError, section: "6.7 Qualified variants" },
    RuleInfo { id: "types.variant.build", status: Status::Draft, kind: Kind::CompileError, section: "6.7 Qualified variants" },
    RuleInfo { id: "types.variant.spread", status: Status::Provisional, kind: Kind::CompileError, section: "6.7 Qualified variants" },
    RuleInfo { id: "types.variant.generic", status: Status::Provisional, kind: Kind::CompileError, section: "6.7 Qualified variants" },
    RuleInfo { id: "types.brand.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.8 Brands" },
    RuleInfo { id: "types.brand.build", status: Status::Approved, kind: Kind::CompileError, section: "6.8 Brands" },
    RuleInfo { id: "types.brand.distinct", status: Status::Approved, kind: Kind::CompileError, section: "6.8 Brands" },
    RuleInfo { id: "types.brand.arith.result", status: Status::Provisional, kind: Kind::Uncatalogued, section: "6.8 Brands" },
    RuleInfo { id: "types.brand.inner", status: Status::Provisional, kind: Kind::CompileError, section: "6.8 Brands" },
    RuleInfo { id: "types.opaque.form", status: Status::Approved, kind: Kind::CompileError, section: "6.9 Opaque types" },
    RuleInfo { id: "types.opaque.build", status: Status::Approved, kind: Kind::CompileError, section: "6.9 Opaque types" },
    RuleInfo { id: "types.opaque.spread", status: Status::Draft, kind: Kind::CompileError, section: "6.9 Opaque types" },
    RuleInfo { id: "types.opaque.pattern", status: Status::Draft, kind: Kind::Uncatalogued, section: "6.9 Opaque types" },
    RuleInfo { id: "types.opaque.sum", status: Status::Provisional, kind: Kind::Uncatalogued, section: "6.9 Opaque types" },
    RuleInfo { id: "types.generic.params", status: Status::Approved, kind: Kind::CompileError, section: "6.10 Generics" },
    RuleInfo { id: "types.generic.noclass", status: Status::Approved, kind: Kind::CompileError, section: "6.10 Generics" },
    RuleInfo { id: "types.generic.args.complete", status: Status::Draft, kind: Kind::CompileError, section: "6.10 Generics" },
    RuleInfo { id: "types.generic.infer", status: Status::Approved, kind: Kind::CompileError, section: "6.10 Generics" },
    RuleInfo { id: "types.generic.explicit", status: Status::Provisional, kind: Kind::CompileError, section: "6.10 Generics" },
    RuleInfo { id: "types.generic.equality", status: Status::Provisional, kind: Kind::CompileError, section: "6.10 Generics" },
    RuleInfo { id: "types.option.def", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.11 Option and Result" },
    RuleInfo { id: "types.result.def", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.11 Option and Result" },
    RuleInfo { id: "types.option.wrap", status: Status::Approved, kind: Kind::CompileError, section: "6.11 Option and Result" },
    RuleInfo { id: "types.union.form", status: Status::Approved, kind: Kind::CompileError, section: "6.12 Unions" },
    RuleInfo { id: "types.collection.kinds", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.13 Arrays, maps and sets" },
    RuleInfo { id: "types.array.literal", status: Status::Approved, kind: Kind::CompileError, section: "6.13 Arrays, maps and sets" },
    RuleInfo { id: "types.collection.items", status: Status::Draft, kind: Kind::CompileError, section: "6.13 Arrays, maps and sets" },
    RuleInfo { id: "types.array.spread", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.13 Arrays, maps and sets" },
    RuleInfo { id: "types.array.spread.count", status: Status::Provisional, kind: Kind::CompileError, section: "6.13 Arrays, maps and sets" },
    RuleInfo { id: "types.collection.empty", status: Status::Approved, kind: Kind::CompileError, section: "6.13 Arrays, maps and sets" },
    RuleInfo { id: "types.collection.empty.literal", status: Status::Provisional, kind: Kind::CompileError, section: "6.13 Arrays, maps and sets" },
    RuleInfo { id: "types.map.key", status: Status::Provisional, kind: Kind::CompileError, section: "6.13 Arrays, maps and sets" },
    RuleInfo { id: "types.map.duplicate", status: Status::Provisional, kind: Kind::CompileError, section: "6.13 Arrays, maps and sets" },
    RuleInfo { id: "types.map.order", status: Status::Provisional, kind: Kind::Uncatalogued, section: "6.13 Arrays, maps and sets" },
    RuleInfo { id: "types.function.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.14 Function types" },
    RuleInfo { id: "types.function.value", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.14 Function types" },
    RuleInfo { id: "types.function.effects", status: Status::Approved, kind: Kind::Uncatalogued, section: "6.14 Function types" },
    RuleInfo { id: "types.nonzero.form", status: Status::Approved, kind: Kind::CompileError, section: "6.15 Non-zero types" },
    RuleInfo { id: "types.nonzero.args", status: Status::Provisional, kind: Kind::CompileError, section: "6.15 Non-zero types" },
    RuleInfo { id: "types.nonzero.literal", status: Status::Provisional, kind: Kind::CompileError, section: "6.15 Non-zero types" },
    RuleInfo { id: "types.nonzero.read", status: Status::Provisional, kind: Kind::Uncatalogued, section: "6.15 Non-zero types" },
    RuleInfo { id: "types.equality.decimal", status: Status::Provisional, kind: Kind::Uncatalogued, section: "6.16 Equality and ordering" },
    RuleInfo { id: "types.equality.time", status: Status::Draft, kind: Kind::Uncatalogued, section: "6.16 Equality and ordering" },
    RuleInfo { id: "types.ordering.sort", status: Status::Approved, kind: Kind::CompileError, section: "6.16 Equality and ordering" },
    RuleInfo { id: "types.equality.hook.none", status: Status::Approved, kind: Kind::CompileError, section: "6.16 Equality and ordering" },
    RuleInfo { id: "expressions.form.value", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.1 Expression forms" },
    RuleInfo { id: "expressions.form.no_index", status: Status::Approved, kind: Kind::CompileError, section: "7.1 Expression forms" },
    RuleInfo { id: "expressions.form.parentheses", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.1 Expression forms" },
    RuleInfo { id: "expressions.precedence.table", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.2 Operators and precedence" },
    RuleInfo { id: "expressions.precedence.associativity", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.2 Operators and precedence" },
    RuleInfo { id: "expressions.precedence.chained_comparison", status: Status::Approved, kind: Kind::CompileError, section: "7.2 Operators and precedence" },
    RuleInfo { id: "expressions.precedence.lambda_body", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.2 Operators and precedence" },
    RuleInfo { id: "expressions.precedence.pipe_step", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.2 Operators and precedence" },
    RuleInfo { id: "expressions.precedence.and_or", status: Status::Approved, kind: Kind::CompileError, section: "7.2 Operators and precedence" },
    RuleInfo { id: "expressions.arithmetic.operators", status: Status::Approved, kind: Kind::CompileError, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.same_type", status: Status::Approved, kind: Kind::CompileError, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.result_type", status: Status::Draft, kind: Kind::Uncatalogued, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.divisor", status: Status::Approved, kind: Kind::CompileError, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.no_remainder", status: Status::Approved, kind: Kind::CompileError, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.negate_overflow", status: Status::Draft, kind: Kind::Defect, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.float", status: Status::Provisional, kind: Kind::Uncatalogued, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.int_division", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.brand", status: Status::Approved, kind: Kind::CompileError, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.brand_limits", status: Status::Draft, kind: Kind::CompileError, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.brand_inner", status: Status::Draft, kind: Kind::CompileError, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.nonzero", status: Status::Provisional, kind: Kind::CompileError, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.arithmetic.strings", status: Status::Approved, kind: Kind::CompileError, section: "7.3 Arithmetic" },
    RuleInfo { id: "expressions.comparison.operators", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.result", status: Status::Draft, kind: Kind::Uncatalogued, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.same_type", status: Status::Draft, kind: Kind::CompileError, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.equality", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.variants", status: Status::Draft, kind: Kind::Uncatalogued, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.collections", status: Status::Provisional, kind: Kind::Uncatalogued, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.functions", status: Status::Approved, kind: Kind::CompileError, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.function_fields", status: Status::Draft, kind: Kind::CompileError, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.ordering", status: Status::Approved, kind: Kind::CompileError, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.time_order", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.duration_order", status: Status::Approved, kind: Kind::Defect, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.string_order", status: Status::Provisional, kind: Kind::Uncatalogued, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.nan", status: Status::Provisional, kind: Kind::Uncatalogued, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.comparison.more_ordering", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.4 Comparison and equality" },
    RuleInfo { id: "expressions.logic.operators", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.5 Logic" },
    RuleInfo { id: "expressions.logic.bool", status: Status::Draft, kind: Kind::CompileError, section: "7.5 Logic" },
    RuleInfo { id: "expressions.logic.no_mixing", status: Status::Approved, kind: Kind::CompileError, section: "7.5 Logic" },
    RuleInfo { id: "expressions.logic.short_circuit", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.5 Logic" },
    RuleInfo { id: "expressions.call.positional", status: Status::Approved, kind: Kind::CompileError, section: "7.6 Calls" },
    RuleInfo { id: "expressions.call.qualified", status: Status::Approved, kind: Kind::CompileError, section: "7.6 Calls" },
    RuleInfo { id: "expressions.call.bare", status: Status::Approved, kind: Kind::CompileError, section: "7.6 Calls" },
    RuleInfo { id: "expressions.call.no_dot_call", status: Status::Approved, kind: Kind::CompileError, section: "7.6 Calls" },
    RuleInfo { id: "expressions.call.function_value", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.6 Calls" },
    RuleInfo { id: "expressions.field.record", status: Status::Approved, kind: Kind::CompileError, section: "7.7 Field access" },
    RuleInfo { id: "expressions.field.brand", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.7 Field access" },
    RuleInfo { id: "expressions.field.sum", status: Status::Provisional, kind: Kind::CompileError, section: "7.7 Field access" },
    RuleInfo { id: "expressions.pipe.steps", status: Status::Approved, kind: Kind::CompileError, section: "7.8 Pipes" },
    RuleInfo { id: "expressions.pipe.two_steps", status: Status::Approved, kind: Kind::CompileError, section: "7.8 Pipes" },
    RuleInfo { id: "expressions.pipe.placeholder", status: Status::Approved, kind: Kind::CompileError, section: "7.8 Pipes" },
    RuleInfo { id: "expressions.pipe.placeholder_outside", status: Status::Draft, kind: Kind::CompileError, section: "7.8 Pipes" },
    RuleInfo { id: "expressions.pipe.placeholder_depth", status: Status::Provisional, kind: Kind::CompileError, section: "7.8 Pipes" },
    RuleInfo { id: "expressions.pipe.head", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.8 Pipes" },
    RuleInfo { id: "expressions.interpolation.other_types", status: Status::Draft, kind: Kind::CompileError, section: "7.9 String interpolation" },
    RuleInfo { id: "expressions.function.form", status: Status::Approved, kind: Kind::CompileError, section: "7.10 Function values" },
    RuleInfo { id: "expressions.function.inferred", status: Status::Approved, kind: Kind::CompileError, section: "7.10 Function values" },
    RuleInfo { id: "expressions.function.inference_fails", status: Status::Provisional, kind: Kind::Uncatalogued, section: "7.10 Function values" },
    RuleInfo { id: "expressions.function.capture", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.10 Function values" },
    RuleInfo { id: "expressions.function.effects", status: Status::Approved, kind: Kind::CompileError, section: "7.10 Function values" },
    RuleInfo { id: "expressions.order.pipe", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.11 Evaluation order" },
    RuleInfo { id: "expressions.order.operands", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.11 Evaluation order" },
    RuleInfo { id: "expressions.order.failure", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.11 Evaluation order" },
    RuleInfo { id: "expressions.statement.unit_call", status: Status::Approved, kind: Kind::Uncatalogued, section: "7.12 Expression statements" },
    RuleInfo { id: "bindings.let.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "8.1 Let bindings" },
    RuleInfo { id: "bindings.let.immutable", status: Status::Approved, kind: Kind::CompileError, section: "8.1 Let bindings" },
    RuleInfo { id: "bindings.let.notype", status: Status::Approved, kind: Kind::CompileError, section: "8.1 Let bindings" },
    RuleInfo { id: "bindings.let.pattern", status: Status::Approved, kind: Kind::CompileError, section: "8.1 Let bindings" },
    RuleInfo { id: "bindings.block.value", status: Status::Approved, kind: Kind::CompileError, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.block.return.last", status: Status::Approved, kind: Kind::CompileError, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.block.fail", status: Status::Approved, kind: Kind::Uncatalogued, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.block.fail.type", status: Status::Draft, kind: Kind::Uncatalogued, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.block.type", status: Status::Draft, kind: Kind::Uncatalogued, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.block.uses", status: Status::Approved, kind: Kind::CompileError, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.block.only", status: Status::Provisional, kind: Kind::CompileError, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.block.terminator", status: Status::Approved, kind: Kind::CompileError, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.block.unit", status: Status::Provisional, kind: Kind::CompileError, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.block.drop", status: Status::Approved, kind: Kind::CompileError, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.match.statement", status: Status::Approved, kind: Kind::Uncatalogued, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.with.statement", status: Status::Provisional, kind: Kind::Uncatalogued, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.block.empty", status: Status::Provisional, kind: Kind::CompileError, section: "8.4 Blocks" },
    RuleInfo { id: "bindings.constant.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "8.5 Constants" },
    RuleInfo { id: "bindings.constant.value", status: Status::Approved, kind: Kind::CompileError, section: "8.5 Constants" },
    RuleInfo { id: "bindings.constant.compile_time", status: Status::Approved, kind: Kind::CompileError, section: "8.5 Constants" },
    RuleInfo { id: "matching.match.expression", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.1 The match expression" },
    RuleInfo { id: "matching.match.only_branching", status: Status::Approved, kind: Kind::CompileError, section: "9.1 The match expression" },
    RuleInfo { id: "matching.match.condition", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.1 The match expression" },
    RuleInfo { id: "matching.match.scrutinee_literal", status: Status::Provisional, kind: Kind::CompileError, section: "9.1 The match expression" },
    RuleInfo { id: "matching.arm.value", status: Status::Approved, kind: Kind::CompileError, section: "9.2 Arms" },
    RuleInfo { id: "matching.arm.type", status: Status::Draft, kind: Kind::CompileError, section: "9.2 Arms" },
    RuleInfo { id: "matching.arm.order", status: Status::Draft, kind: Kind::Uncatalogued, section: "9.2 Arms" },
    RuleInfo { id: "matching.arm.unreachable", status: Status::Approved, kind: Kind::CompileError, section: "9.2 Arms" },
    RuleInfo { id: "matching.pattern.kinds", status: Status::Approved, kind: Kind::CompileError, section: "9.3 Patterns" },
    RuleInfo { id: "matching.pattern.name", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.3 Patterns" },
    RuleInfo { id: "matching.literal.match", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.4 Literal and range patterns" },
    RuleInfo { id: "matching.literal.float", status: Status::Provisional, kind: Kind::CompileError, section: "9.4 Literal and range patterns" },
    RuleInfo { id: "matching.range.forms", status: Status::Approved, kind: Kind::CompileError, section: "9.4 Literal and range patterns" },
    RuleInfo { id: "matching.range.types", status: Status::Provisional, kind: Kind::CompileError, section: "9.4 Literal and range patterns" },
    RuleInfo { id: "matching.range.empty", status: Status::Provisional, kind: Kind::CompileError, section: "9.4 Literal and range patterns" },
    RuleInfo { id: "matching.variant.no_fields", status: Status::Approved, kind: Kind::CompileError, section: "9.5 Variant and record patterns" },
    RuleInfo { id: "matching.variant.braces", status: Status::Provisional, kind: Kind::CompileError, section: "9.5 Variant and record patterns" },
    RuleInfo { id: "matching.record.fields", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.5 Variant and record patterns" },
    RuleInfo { id: "matching.record.all_fields", status: Status::Draft, kind: Kind::CompileError, section: "9.5 Variant and record patterns" },
    RuleInfo { id: "matching.record.shorthand", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.5 Variant and record patterns" },
    RuleInfo { id: "matching.record.field_order", status: Status::Provisional, kind: Kind::Uncatalogued, section: "9.5 Variant and record patterns" },
    RuleInfo { id: "matching.brand.pattern", status: Status::Provisional, kind: Kind::Uncatalogued, section: "9.5 Variant and record patterns" },
    RuleInfo { id: "matching.array.forms", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.6 Array patterns" },
    RuleInfo { id: "matching.array.rest_position", status: Status::Provisional, kind: Kind::CompileError, section: "9.6 Array patterns" },
    RuleInfo { id: "matching.or.alternatives", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.7 Or-patterns and as" },
    RuleInfo { id: "matching.or.same_names", status: Status::Draft, kind: Kind::CompileError, section: "9.7 Or-patterns and as" },
    RuleInfo { id: "matching.as.binds", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.7 Or-patterns and as" },
    RuleInfo { id: "matching.as.type", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.7 Or-patterns and as" },
    RuleInfo { id: "matching.type.pattern", status: Status::Provisional, kind: Kind::CompileError, section: "9.7 Or-patterns and as" },
    RuleInfo { id: "matching.as.precedence", status: Status::Provisional, kind: Kind::Uncatalogued, section: "9.7 Or-patterns and as" },
    RuleInfo { id: "matching.template.binds", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.8 String templates" },
    RuleInfo { id: "matching.template.separated", status: Status::Approved, kind: Kind::CompileError, section: "9.8 String templates" },
    RuleInfo { id: "matching.template.shortest", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.8 String templates" },
    RuleInfo { id: "matching.template.empty", status: Status::Provisional, kind: Kind::Uncatalogued, section: "9.8 String templates" },
    RuleInfo { id: "matching.template.alone", status: Status::Provisional, kind: Kind::CompileError, section: "9.8 String templates" },
    RuleInfo { id: "matching.guard.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.9 Guards" },
    RuleInfo { id: "matching.guard.bool", status: Status::Draft, kind: Kind::CompileError, section: "9.9 Guards" },
    RuleInfo { id: "matching.guard.no_coverage", status: Status::Approved, kind: Kind::CompileError, section: "9.9 Guards" },
    RuleInfo { id: "matching.guard.effects", status: Status::Provisional, kind: Kind::CompileError, section: "9.9 Guards" },
    RuleInfo { id: "matching.coverage.complete", status: Status::Approved, kind: Kind::CompileError, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.by_values", status: Status::Draft, kind: Kind::Uncatalogued, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.no_wildcard_variants", status: Status::Approved, kind: Kind::CompileError, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.listed_variants", status: Status::Approved, kind: Kind::CompileError, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.sole_name", status: Status::Approved, kind: Kind::CompileError, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.position", status: Status::Provisional, kind: Kind::CompileError, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.ignored_fields", status: Status::Approved, kind: Kind::CompileError, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.wildcard_numbers", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.wildcard_other", status: Status::Provisional, kind: Kind::Uncatalogued, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.int", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.int_bounds", status: Status::Draft, kind: Kind::Uncatalogued, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.decimal", status: Status::Draft, kind: Kind::Uncatalogued, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.arrays", status: Status::Draft, kind: Kind::Uncatalogued, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.unions", status: Status::Approved, kind: Kind::CompileError, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.type_pattern", status: Status::Provisional, kind: Kind::Uncatalogued, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.coverage.final_states", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.10 Covering every case" },
    RuleInfo { id: "matching.several.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "9.11 Several values" },
    RuleInfo { id: "matching.several.count", status: Status::Approved, kind: Kind::CompileError, section: "9.11 Several values" },
    RuleInfo { id: "matching.several.or_rows", status: Status::Provisional, kind: Kind::Uncatalogued, section: "9.11 Several values" },
    RuleInfo { id: "matching.let.definition", status: Status::Draft, kind: Kind::CompileError, section: "9.12 Patterns in let" },
    RuleInfo { id: "functions.declaration.form", status: Status::Approved, kind: Kind::CompileError, section: "10.1 Declarations" },
    RuleInfo { id: "functions.declaration.annotated", status: Status::Approved, kind: Kind::CompileError, section: "10.1 Declarations" },
    RuleInfo { id: "functions.declaration.no_overloading", status: Status::Approved, kind: Kind::CompileError, section: "10.1 Declarations" },
    RuleInfo { id: "functions.declaration.nested", status: Status::Provisional, kind: Kind::CompileError, section: "10.1 Declarations" },
    RuleInfo { id: "functions.lines.position", status: Status::Approved, kind: Kind::CompileError, section: "10.2 The needs and fails lines" },
    RuleInfo { id: "functions.lines.only_when_needed", status: Status::Approved, kind: Kind::CompileError, section: "10.2 The needs and fails lines" },
    RuleInfo { id: "functions.lines.order_in_line", status: Status::Provisional, kind: Kind::CompileError, section: "10.2 The needs and fails lines" },
    RuleInfo { id: "functions.namespace.declare", status: Status::Approved, kind: Kind::Uncatalogued, section: "10.3 Type namespaces" },
    RuleInfo { id: "functions.namespace.parameters", status: Status::Approved, kind: Kind::Uncatalogued, section: "10.3 Type namespaces" },
    RuleInfo { id: "functions.namespace.owner_module", status: Status::Provisional, kind: Kind::CompileError, section: "10.3 Type namespaces" },
    RuleInfo { id: "functions.namespace.other_kinds", status: Status::Provisional, kind: Kind::CompileError, section: "10.3 Type namespaces" },
    RuleInfo { id: "functions.parameter.form", status: Status::Approved, kind: Kind::CompileError, section: "10.4 Parameters" },
    RuleInfo { id: "functions.parameter.required", status: Status::Approved, kind: Kind::CompileError, section: "10.4 Parameters" },
    RuleInfo { id: "functions.parameter.no_patterns", status: Status::Approved, kind: Kind::CompileError, section: "10.4 Parameters" },
    RuleInfo { id: "functions.body.block", status: Status::Approved, kind: Kind::CompileError, section: "10.6 Body and return" },
    RuleInfo { id: "functions.body.unit", status: Status::Approved, kind: Kind::CompileError, section: "10.6 Body and return" },
    RuleInfo { id: "functions.body.return_type", status: Status::Draft, kind: Kind::CompileError, section: "10.6 Body and return" },
    RuleInfo { id: "functions.recursion.allowed", status: Status::Approved, kind: Kind::Uncatalogued, section: "10.7 Recursion and tail calls" },
    RuleInfo { id: "functions.recursion.stack", status: Status::Approved, kind: Kind::Defect, section: "10.7 Recursion and tail calls" },
    RuleInfo { id: "functions.tail.guaranteed", status: Status::Approved, kind: Kind::Uncatalogued, section: "10.7 Recursion and tail calls" },
    RuleInfo { id: "functions.tail.position", status: Status::Draft, kind: Kind::Uncatalogued, section: "10.7 Recursion and tail calls" },
    RuleInfo { id: "functions.tail.marked", status: Status::Provisional, kind: Kind::Uncatalogued, section: "10.7 Recursion and tail calls" },
    RuleInfo { id: "functions.tail.else", status: Status::Provisional, kind: Kind::Uncatalogued, section: "10.7 Recursion and tail calls" },
    RuleInfo { id: "functions.tail.pipe", status: Status::Provisional, kind: Kind::Uncatalogued, section: "10.7 Recursion and tail calls" },
    RuleInfo { id: "functions.tail.handlers", status: Status::Provisional, kind: Kind::Uncatalogued, section: "10.7 Recursion and tail calls" },
    RuleInfo { id: "functions.tail.function_values", status: Status::Provisional, kind: Kind::Uncatalogued, section: "10.7 Recursion and tail calls" },
    RuleInfo { id: "capabilities.capability.operations", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.1 Capabilities" },
    RuleInfo { id: "capabilities.capability.sources", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.1 Capabilities" },
    RuleInfo { id: "capabilities.effect.form", status: Status::Approved, kind: Kind::CompileError, section: "11.2 Effect declarations" },
    RuleInfo { id: "capabilities.effect.operation", status: Status::Approved, kind: Kind::CompileError, section: "11.2 Effect declarations" },
    RuleInfo { id: "capabilities.effect.signature", status: Status::Draft, kind: Kind::CompileError, section: "11.2 Effect declarations" },
    RuleInfo { id: "capabilities.effect.fails", status: Status::Approved, kind: Kind::CompileError, section: "11.2 Effect declarations" },
    RuleInfo { id: "capabilities.effect.only_failures", status: Status::Approved, kind: Kind::CompileError, section: "11.2 Effect declarations" },
    RuleInfo { id: "capabilities.operation.generic", status: Status::Provisional, kind: Kind::Uncatalogued, section: "11.2 Effect declarations" },
    RuleInfo { id: "capabilities.effect.generic", status: Status::Provisional, kind: Kind::CompileError, section: "11.2 Effect declarations" },
    RuleInfo { id: "capabilities.needs.complete", status: Status::Approved, kind: Kind::CompileError, section: "11.3 Needing and calling capabilities" },
    RuleInfo { id: "capabilities.needs.used", status: Status::Approved, kind: Kind::CompileError, section: "11.3 Needing and calling capabilities" },
    RuleInfo { id: "capabilities.needs.transitive", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.3 Needing and calling capabilities" },
    RuleInfo { id: "capabilities.call.qualified", status: Status::Approved, kind: Kind::CompileError, section: "11.3 Needing and calling capabilities" },
    RuleInfo { id: "capabilities.call.waits", status: Status::Approved, kind: Kind::CompileError, section: "11.3 Needing and calling capabilities" },
    RuleInfo { id: "capabilities.tag.purpose", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.4 Tagged capabilities" },
    RuleInfo { id: "capabilities.tag.form", status: Status::Approved, kind: Kind::CompileError, section: "11.4 Tagged capabilities" },
    RuleInfo { id: "capabilities.tag.listed", status: Status::Approved, kind: Kind::CompileError, section: "11.4 Tagged capabilities" },
    RuleInfo { id: "capabilities.tag.declare", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.4 Tagged capabilities" },
    RuleInfo { id: "capabilities.tag.install", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.4 Tagged capabilities" },
    RuleInfo { id: "capabilities.tag.one_per_with", status: Status::Provisional, kind: Kind::Uncatalogued, section: "11.4 Tagged capabilities" },
    RuleInfo { id: "capabilities.tag.mixed", status: Status::Provisional, kind: Kind::CompileError, section: "11.4 Tagged capabilities" },
    RuleInfo { id: "capabilities.handler.form", status: Status::Approved, kind: Kind::CompileError, section: "Declaration" },
    RuleInfo { id: "capabilities.handler.body_order", status: Status::Approved, kind: Kind::CompileError, section: "Declaration" },
    RuleInfo { id: "capabilities.handler.setup", status: Status::Approved, kind: Kind::Uncatalogued, section: "Declaration" },
    RuleInfo { id: "capabilities.handler.setup_statements", status: Status::Provisional, kind: Kind::CompileError, section: "Declaration" },
    RuleInfo { id: "capabilities.handler.needs", status: Status::Approved, kind: Kind::CompileError, section: "Declaration" },
    RuleInfo { id: "capabilities.handler.not_self", status: Status::Approved, kind: Kind::CompileError, section: "Declaration" },
    RuleInfo { id: "capabilities.handler.fails", status: Status::Approved, kind: Kind::CompileError, section: "Declaration" },
    RuleInfo { id: "capabilities.handler.stateless", status: Status::Approved, kind: Kind::CompileError, section: "Declaration" },
    RuleInfo { id: "capabilities.handler.machine_start", status: Status::Approved, kind: Kind::CompileError, section: "Declaration" },
    RuleInfo { id: "capabilities.handler.machine_in_setup", status: Status::Provisional, kind: Kind::CompileError, section: "Declaration" },
    RuleInfo { id: "capabilities.handler.complete", status: Status::Draft, kind: Kind::CompileError, section: "Operations" },
    RuleInfo { id: "capabilities.handler.operation_types", status: Status::Approved, kind: Kind::CompileError, section: "Operations" },
    RuleInfo { id: "capabilities.handler.operation_arity", status: Status::Draft, kind: Kind::CompileError, section: "Operations" },
    RuleInfo { id: "capabilities.handler.parameter_names", status: Status::Provisional, kind: Kind::CompileError, section: "Operations" },
    RuleInfo { id: "capabilities.handler.operation_body", status: Status::Draft, kind: Kind::CompileError, section: "Operations" },
    RuleInfo { id: "capabilities.handler.operation_fails", status: Status::Approved, kind: Kind::CompileError, section: "Operations" },
    RuleInfo { id: "capabilities.handler.returns_once", status: Status::Approved, kind: Kind::CompileError, section: "Operations" },
    RuleInfo { id: "capabilities.cleanup.runs", status: Status::Approved, kind: Kind::Uncatalogued, section: "Cleanup" },
    RuleInfo { id: "capabilities.cleanup.needs", status: Status::Approved, kind: Kind::Uncatalogued, section: "Cleanup" },
    RuleInfo { id: "capabilities.cleanup.no_fail", status: Status::Approved, kind: Kind::CompileError, section: "Cleanup" },
    RuleInfo { id: "capabilities.cleanup.unit", status: Status::Draft, kind: Kind::CompileError, section: "Cleanup" },
    RuleInfo { id: "capabilities.cleanup.only_handlers", status: Status::Approved, kind: Kind::CompileError, section: "Cleanup" },
    RuleInfo { id: "capabilities.cleanup.setup_failed", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Cleanup" },
    RuleInfo { id: "capabilities.cleanup.order", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Cleanup" },
    RuleInfo { id: "capabilities.cleanup.defect", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Cleanup" },
    RuleInfo { id: "capabilities.with.statement", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.block", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.statement_cleanup", status: Status::Draft, kind: Kind::Uncatalogued, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.setup", status: Status::Draft, kind: Kind::Uncatalogued, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.region", status: Status::Approved, kind: Kind::CompileError, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.provides", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.handler_needs", status: Status::Draft, kind: Kind::CompileError, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.fails", status: Status::Approved, kind: Kind::CompileError, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.fails_form", status: Status::Provisional, kind: Kind::CompileError, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.same_capability", status: Status::Provisional, kind: Kind::Uncatalogued, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.block_value", status: Status::Provisional, kind: Kind::CompileError, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.placement", status: Status::Provisional, kind: Kind::CompileError, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.with.unused", status: Status::Provisional, kind: Kind::CompileError, section: "11.6 Putting handlers in place" },
    RuleInfo { id: "capabilities.group.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.6a Handler groups" },
    RuleInfo { id: "capabilities.group.not_empty", status: Status::Provisional, kind: Kind::CompileError, section: "11.6a Handler groups" },
    RuleInfo { id: "capabilities.group.install", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.6a Handler groups" },
    RuleInfo { id: "capabilities.group.try", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.6a Handler groups" },
    RuleInfo { id: "capabilities.group.needs", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.6a Handler groups" },
    RuleInfo { id: "capabilities.lambda.receiver", status: Status::Draft, kind: Kind::Uncatalogued, section: "11.7 Function values and handlers" },
    RuleInfo { id: "capabilities.lambda.escape", status: Status::Approved, kind: Kind::CompileError, section: "11.7 Function values and handlers" },
    RuleInfo { id: "capabilities.lambda.tasks", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.7 Function values and handlers" },
    RuleInfo { id: "capabilities.lambda.escape_check", status: Status::Approved, kind: Kind::CompileError, section: "11.7 Function values and handlers" },
    RuleInfo { id: "capabilities.main.fakes", status: Status::Approved, kind: Kind::Uncatalogued, section: "11.8 Entry point and host handlers" },
    RuleInfo { id: "failures.outcome.failure", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.1 Outcomes" },
    RuleInfo { id: "failures.outcome.absence", status: Status::Approved, kind: Kind::CompileError, section: "12.1 Outcomes" },
    RuleInfo { id: "failures.outcome.defect", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.1 Outcomes" },
    RuleInfo { id: "failures.type.sum", status: Status::Approved, kind: Kind::CompileError, section: "12.2 Failure types" },
    RuleInfo { id: "failures.type.only_sum", status: Status::Approved, kind: Kind::CompileError, section: "12.2 Failure types" },
    RuleInfo { id: "failures.type.role", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.2 Failure types" },
    RuleInfo { id: "failures.fails.complete", status: Status::Approved, kind: Kind::CompileError, section: "12.3 Fails lines" },
    RuleInfo { id: "failures.fails.used", status: Status::Provisional, kind: Kind::CompileError, section: "12.3 Fails lines" },
    RuleInfo { id: "failures.fails.no_union", status: Status::Approved, kind: Kind::CompileError, section: "12.3 Fails lines" },
    RuleInfo { id: "failures.fail.form", status: Status::Approved, kind: Kind::CompileError, section: "12.4 Failing" },
    RuleInfo { id: "failures.fail.never", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.4 Failing" },
    RuleInfo { id: "failures.fail.unreachable", status: Status::Provisional, kind: Kind::CompileError, section: "12.4 Failing" },
    RuleInfo { id: "failures.try.marked", status: Status::Approved, kind: Kind::CompileError, section: "12.5 Marking calls with try" },
    RuleInfo { id: "failures.try.can_fail", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.5 Marking calls with try" },
    RuleInfo { id: "failures.try.passes_on", status: Status::Approved, kind: Kind::CompileError, section: "12.5 Marking calls with try" },
    RuleInfo { id: "failures.try.one_call", status: Status::Approved, kind: Kind::CompileError, section: "12.5 Marking calls with try" },
    RuleInfo { id: "failures.keyword.scope", status: Status::Approved, kind: Kind::CompileError, section: "12.5 Marking calls with try" },
    RuleInfo { id: "failures.try.one_per_statement", status: Status::Approved, kind: Kind::CompileError, section: "12.5 Marking calls with try" },
    RuleInfo { id: "failures.try.pipe", status: Status::Approved, kind: Kind::CompileError, section: "12.5 Marking calls with try" },
    RuleInfo { id: "failures.try.extra", status: Status::Provisional, kind: Kind::CompileError, section: "12.5 Marking calls with try" },
    RuleInfo { id: "failures.try.precedence", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.5 Marking calls with try" },
    RuleInfo { id: "failures.try.else", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.5 Marking calls with try" },
    RuleInfo { id: "failures.handle.only_catch", status: Status::Approved, kind: Kind::CompileError, section: "12.6 Handling with catch" },
    RuleInfo { id: "failures.catch.result", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.6 Handling with catch" },
    RuleInfo { id: "failures.catch.all", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.6 Handling with catch" },
    RuleInfo { id: "failures.catch.error_type", status: Status::Draft, kind: Kind::Uncatalogued, section: "12.6 Handling with catch" },
    RuleInfo { id: "failures.catch.some", status: Status::Approved, kind: Kind::CompileError, section: "12.6 Handling with catch" },
    RuleInfo { id: "failures.catch.rest", status: Status::Approved, kind: Kind::CompileError, section: "12.6 Handling with catch" },
    RuleInfo { id: "failures.catch.block", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.6 Handling with catch" },
    RuleInfo { id: "failures.catch.unknown", status: Status::Provisional, kind: Kind::CompileError, section: "12.6 Handling with catch" },
    RuleInfo { id: "failures.catch.nothing", status: Status::Provisional, kind: Kind::CompileError, section: "12.6 Handling with catch" },
    RuleInfo { id: "failures.result.data", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.6 Handling with catch" },
    RuleInfo { id: "failures.union.where", status: Status::Approved, kind: Kind::CompileError, section: "12.7 Unions" },
    RuleInfo { id: "failures.union.members", status: Status::Approved, kind: Kind::CompileError, section: "12.7 Unions" },
    RuleInfo { id: "failures.union.identity", status: Status::Provisional, kind: Kind::CompileError, section: "12.7 Unions" },
    RuleInfo { id: "failures.union.fail", status: Status::Provisional, kind: Kind::Uncatalogued, section: "12.7 Unions" },
    RuleInfo { id: "failures.refail.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.8 Failing again" },
    RuleInfo { id: "failures.generic.param", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.9 Generic failures" },
    RuleInfo { id: "failures.generic.fill", status: Status::Approved, kind: Kind::CompileError, section: "12.9 Generic failures" },
    RuleInfo { id: "failures.generic.union", status: Status::Provisional, kind: Kind::CompileError, section: "12.9 Generic failures" },
    RuleInfo { id: "failures.generic.report", status: Status::Provisional, kind: Kind::Uncatalogued, section: "12.9 Generic failures" },
    RuleInfo { id: "failures.lambda.no_fail", status: Status::Approved, kind: Kind::CompileError, section: "12.10 Function values and failures" },
    RuleInfo { id: "failures.lambda.receiver", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.10 Function values and failures" },
    RuleInfo { id: "failures.lambda.user_functions", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.10 Function values and failures" },
    RuleInfo { id: "failures.elsewhere.none", status: Status::Approved, kind: Kind::CompileError, section: "12.11 Code that runs elsewhere" },
    RuleInfo { id: "failures.elsewhere.machine", status: Status::Approved, kind: Kind::CompileError, section: "12.11 Code that runs elsewhere" },
    RuleInfo { id: "failures.elsewhere.cleanup", status: Status::Approved, kind: Kind::CompileError, section: "12.11 Code that runs elsewhere" },
    RuleInfo { id: "failures.defect.list", status: Status::Provisional, kind: Kind::Uncatalogued, section: "12.12 Defects" },
    RuleInfo { id: "failures.builtin.types", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.13 Built-in failure types" },
    RuleInfo { id: "failures.builtin.timed_out", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.13 Built-in failure types" },
    RuleInfo { id: "failures.builtin.temporal", status: Status::Approved, kind: Kind::Uncatalogued, section: "12.13 Built-in failure types" },
    RuleInfo { id: "machines.decl.form", status: Status::Approved, kind: Kind::CompileError, section: "13.1 Declaration" },
    RuleInfo { id: "machines.decl.context_type", status: Status::Approved, kind: Kind::CompileError, section: "13.1 Declaration" },
    RuleInfo { id: "machines.decl.rejection_type", status: Status::Draft, kind: Kind::CompileError, section: "13.1 Declaration" },
    RuleInfo { id: "machines.decl.event_type", status: Status::Provisional, kind: Kind::CompileError, section: "13.1 Declaration" },
    RuleInfo { id: "machines.decl.generic", status: Status::Provisional, kind: Kind::CompileError, section: "13.1 Declaration" },
    RuleInfo { id: "machines.decl.needs", status: Status::Approved, kind: Kind::CompileError, section: "13.1 Declaration" },
    RuleInfo { id: "machines.decl.needs_exact", status: Status::Draft, kind: Kind::CompileError, section: "13.1 Declaration" },
    RuleInfo { id: "machines.decl.no_fails", status: Status::Draft, kind: Kind::CompileError, section: "13.1 Declaration" },
    RuleInfo { id: "machines.initial.returns", status: Status::Approved, kind: Kind::CompileError, section: "13.2 Context and initial" },
    RuleInfo { id: "machines.initial.pure", status: Status::Approved, kind: Kind::CompileError, section: "13.2 Context and initial" },
    RuleInfo { id: "machines.initial.omitted", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.2 Context and initial" },
    RuleInfo { id: "machines.initial.required", status: Status::Approved, kind: Kind::CompileError, section: "13.2 Context and initial" },
    RuleInfo { id: "machines.initial.context_required", status: Status::Draft, kind: Kind::CompileError, section: "13.2 Context and initial" },
    RuleInfo { id: "machines.initial.unit", status: Status::Provisional, kind: Kind::CompileError, section: "13.2 Context and initial" },
    RuleInfo { id: "machines.context.read", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.2 Context and initial" },
    RuleInfo { id: "machines.context.not_in_initial", status: Status::Draft, kind: Kind::CompileError, section: "13.2 Context and initial" },
    RuleInfo { id: "machines.state.block", status: Status::Approved, kind: Kind::CompileError, section: "13.3 States" },
    RuleInfo { id: "machines.state.start", status: Status::Approved, kind: Kind::CompileError, section: "13.3 States" },
    RuleInfo { id: "machines.state.start_one", status: Status::Draft, kind: Kind::CompileError, section: "13.3 States" },
    RuleInfo { id: "machines.state.fields", status: Status::Approved, kind: Kind::CompileError, section: "13.3 States" },
    RuleInfo { id: "machines.state.final", status: Status::Approved, kind: Kind::CompileError, section: "13.3 States" },
    RuleInfo { id: "machines.state.final_optional", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.3 States" },
    RuleInfo { id: "machines.state.unique", status: Status::Draft, kind: Kind::CompileError, section: "13.3 States" },
    RuleInfo { id: "machines.state.unreachable", status: Status::Provisional, kind: Kind::CompileError, section: "13.3 States" },
    RuleInfo { id: "machines.state.item_order", status: Status::Provisional, kind: Kind::CompileError, section: "13.3 States" },
    RuleInfo { id: "machines.on.form", status: Status::Approved, kind: Kind::CompileError, section: "13.4 Handling events" },
    RuleInfo { id: "machines.on.when", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.4 Handling events" },
    RuleInfo { id: "machines.on.order", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.4 Handling events" },
    RuleInfo { id: "machines.on.cover", status: Status::Approved, kind: Kind::CompileError, section: "13.4 Handling events" },
    RuleInfo { id: "machines.on.explicit", status: Status::Approved, kind: Kind::CompileError, section: "13.4 Handling events" },
    RuleInfo { id: "machines.on.no_shadow", status: Status::Draft, kind: Kind::CompileError, section: "13.4 Handling events" },
    RuleInfo { id: "machines.on.unreachable", status: Status::Provisional, kind: Kind::CompileError, section: "13.4 Handling events" },
    RuleInfo { id: "machines.on.one_at_a_time", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.4 Handling events" },
    RuleInfo { id: "machines.target.enter", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.target.fields", status: Status::Draft, kind: Kind::CompileError, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.target.reenter", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.target.expression", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.target.type", status: Status::Provisional, kind: Kind::CompileError, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.outcome.match", status: Status::Provisional, kind: Kind::Uncatalogued, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.stay.keeps", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.stay.timers", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.outcome.stay_after_result", status: Status::Provisional, kind: Kind::Uncatalogued, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.set.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.set.fields", status: Status::Draft, kind: Kind::CompileError, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.reject.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.reject.no_set", status: Status::Draft, kind: Kind::CompileError, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.reject.type", status: Status::Draft, kind: Kind::CompileError, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.reject.who_sees", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.reject.events_only", status: Status::Draft, kind: Kind::CompileError, section: "13.5 Outcomes: targets, stay, set and reject" },
    RuleInfo { id: "machines.transition.pure", status: Status::Approved, kind: Kind::CompileError, section: "13.6 Transitions are pure" },
    RuleInfo { id: "machines.transition.no_fail", status: Status::Approved, kind: Kind::CompileError, section: "13.6 Transitions are pure" },
    RuleInfo { id: "machines.work.start", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.7 Work" },
    RuleInfo { id: "machines.work.capability", status: Status::Approved, kind: Kind::CompileError, section: "13.7 Work" },
    RuleInfo { id: "machines.work.catch", status: Status::Approved, kind: Kind::CompileError, section: "13.7 Work" },
    RuleInfo { id: "machines.work.arms", status: Status::Approved, kind: Kind::CompileError, section: "13.7 Work" },
    RuleInfo { id: "machines.work.only_effects", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.7 Work" },
    RuleInfo { id: "machines.work.handlers", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.7 Work" },
    RuleInfo { id: "machines.work.catch_kinds", status: Status::Provisional, kind: Kind::CompileError, section: "13.7 Work" },
    RuleInfo { id: "machines.work.count", status: Status::Provisional, kind: Kind::CompileError, section: "13.7 Work" },
    RuleInfo { id: "machines.work.cant_fail", status: Status::Provisional, kind: Kind::CompileError, section: "13.7 Work" },
    RuleInfo { id: "machines.work.machines", status: Status::Provisional, kind: Kind::CompileError, section: "13.7 Work" },
    RuleInfo { id: "machines.work.ordering", status: Status::Provisional, kind: Kind::Uncatalogued, section: "13.7 Work" },
    RuleInfo { id: "machines.after.start", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.8 Timers" },
    RuleInfo { id: "machines.after.duration", status: Status::Approved, kind: Kind::CompileError, section: "13.8 Timers" },
    RuleInfo { id: "machines.after.clock", status: Status::Approved, kind: Kind::CompileError, section: "13.8 Timers" },
    RuleInfo { id: "machines.after.steady", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.8 Timers" },
    RuleInfo { id: "machines.after.several", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.8 Timers" },
    RuleInfo { id: "machines.after.fixed_time", status: Status::Approved, kind: Kind::CompileError, section: "13.8 Timers" },
    RuleInfo { id: "machines.after.same_moment", status: Status::Provisional, kind: Kind::Uncatalogued, section: "13.8 Timers" },
    RuleInfo { id: "machines.after.not_positive", status: Status::Provisional, kind: Kind::Uncatalogued, section: "13.8 Timers" },
    RuleInfo { id: "machines.leave.cancel", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.9 Leaving a state" },
    RuleInfo { id: "machines.leave.reenter", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.9 Leaving a state" },
    RuleInfo { id: "machines.capability.name", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.11 The machine capability" },
    RuleInfo { id: "machines.capability.needs", status: Status::Approved, kind: Kind::CompileError, section: "13.11 The machine capability" },
    RuleInfo { id: "machines.capability.run", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.11 The machine capability" },
    RuleInfo { id: "machines.capability.run_forms", status: Status::Draft, kind: Kind::Uncatalogued, section: "13.11 The machine capability" },
    RuleInfo { id: "machines.capability.run_needs", status: Status::Draft, kind: Kind::CompileError, section: "13.11 The machine capability" },
    RuleInfo { id: "machines.capability.region_end", status: Status::Draft, kind: Kind::Uncatalogued, section: "13.11 The machine capability" },
    RuleInfo { id: "machines.capability.fake", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.11 The machine capability" },
    RuleInfo { id: "machines.capability.fake_form", status: Status::Open, kind: Kind::Uncatalogued, section: "13.11 The machine capability" },
    RuleInfo { id: "machines.capability.other_region", status: Status::Provisional, kind: Kind::Defect, section: "13.11 The machine capability" },
    RuleInfo { id: "machines.start", status: Status::Approved, kind: Kind::CompileError, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.send", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.wait_event", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.wait_event.rejection", status: Status::Approved, kind: Kind::CompileError, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.wait_event.never", status: Status::Draft, kind: Kind::Uncatalogued, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.snapshot.call", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.ops.ended", status: Status::Approved, kind: Kind::CompileError, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.ops.final_queued", status: Status::Provisional, kind: Kind::Uncatalogued, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.done", status: Status::Approved, kind: Kind::CompileError, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.done.final_required", status: Status::Approved, kind: Kind::CompileError, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.done.no_fail", status: Status::Approved, kind: Kind::CompileError, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.done.type", status: Status::Provisional, kind: Kind::CompileError, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.done.already_ended", status: Status::Provisional, kind: Kind::Uncatalogued, section: "13.12 start, send, wait, snapshot and done" },
    RuleInfo { id: "machines.address.value", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.13 Address and Snapshot" },
    RuleInfo { id: "machines.address.equality", status: Status::Provisional, kind: Kind::CompileError, section: "13.13 Address and Snapshot" },
    RuleInfo { id: "machines.snapshot.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.13 Address and Snapshot" },
    RuleInfo { id: "machines.snapshot.copy", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.13 Address and Snapshot" },
    RuleInfo { id: "machines.end.when", status: Status::Approved, kind: Kind::Uncatalogued, section: "13.14 Ending and MachineEnded" },
    RuleInfo { id: "machines.background", status: Status::Approved, kind: Kind::CompileError, section: "13.15 Background work" },
    RuleInfo { id: "tasks.capability.needs", status: Status::Approved, kind: Kind::CompileError, section: "14.1 The Tasks capability" },
    RuleInfo { id: "tasks.capability.operations", status: Status::Approved, kind: Kind::CompileError, section: "14.1 The Tasks capability" },
    RuleInfo { id: "tasks.capability.replace", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.1 The Tasks capability" },
    RuleInfo { id: "tasks.capability.handler_form", status: Status::Open, kind: Kind::Uncatalogued, section: "14.1 The Tasks capability" },
    RuleInfo { id: "tasks.signature.exact", status: Status::Provisional, kind: Kind::Uncatalogued, section: "14.1 The Tasks capability" },
    RuleInfo { id: "tasks.all.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.2 Tasks.all" },
    RuleInfo { id: "tasks.all.order", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.2 Tasks.all" },
    RuleInfo { id: "tasks.first.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.3 Tasks.first" },
    RuleInfo { id: "tasks.first.result", status: Status::Approved, kind: Kind::CompileError, section: "14.3 Tasks.first" },
    RuleInfo { id: "tasks.first.all_fail", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.3 Tasks.first" },
    RuleInfo { id: "tasks.first.error_order", status: Status::Provisional, kind: Kind::Uncatalogued, section: "14.3 Tasks.first" },
    RuleInfo { id: "tasks.first.empty", status: Status::Provisional, kind: Kind::Uncatalogued, section: "14.3 Tasks.first" },
    RuleInfo { id: "tasks.within.form", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.4 Tasks.within and TimedOut" },
    RuleInfo { id: "tasks.within.caller", status: Status::Approved, kind: Kind::CompileError, section: "14.4 Tasks.within and TimedOut" },
    RuleInfo { id: "tasks.within.limit_field", status: Status::Draft, kind: Kind::Uncatalogued, section: "14.4 Tasks.within and TimedOut" },
    RuleInfo { id: "tasks.within.stop_point", status: Status::Draft, kind: Kind::Uncatalogued, section: "14.4 Tasks.within and TimedOut" },
    RuleInfo { id: "tasks.within.late_value", status: Status::Provisional, kind: Kind::Uncatalogued, section: "14.4 Tasks.within and TimedOut" },
    RuleInfo { id: "tasks.within.clock", status: Status::Approved, kind: Kind::CompileError, section: "14.4 Tasks.within and TimedOut" },
    RuleInfo { id: "tasks.limit.required", status: Status::Approved, kind: Kind::CompileError, section: "14.5 The limit" },
    RuleInfo { id: "tasks.limit.type", status: Status::Open, kind: Kind::Uncatalogued, section: "14.5 The limit" },
    RuleInfo { id: "tasks.limit.below_one", status: Status::Provisional, kind: Kind::Defect, section: "14.5 The limit" },
    RuleInfo { id: "tasks.scope.own", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.6 Structure" },
    RuleInfo { id: "tasks.scope.no_outlive", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.6 Structure" },
    RuleInfo { id: "tasks.scope.no_handles", status: Status::Approved, kind: Kind::CompileError, section: "14.6 Structure" },
    RuleInfo { id: "tasks.fail.call_unmarked", status: Status::Approved, kind: Kind::CompileError, section: "14.7 Tasks can't fail" },
    RuleInfo { id: "tasks.capture", status: Status::Approved, kind: Kind::CompileError, section: "14.8 Capture, memory and sharing" },
    RuleInfo { id: "tasks.memory.separate", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.8 Capture, memory and sharing" },
    RuleInfo { id: "tasks.share.machines", status: Status::Approved, kind: Kind::CompileError, section: "14.8 Capture, memory and sharing" },
    RuleInfo { id: "tasks.parallel", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.9 Waiting and parallelism" },
    RuleInfo { id: "tasks.cancel.scope", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.10 Cancellation" },
    RuleInfo { id: "tasks.cancel.stop", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.10 Cancellation" },
    RuleInfo { id: "tasks.cancel.cleanup", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.10 Cancellation" },
    RuleInfo { id: "tasks.cancel.no_form", status: Status::Draft, kind: Kind::CompileError, section: "14.10 Cancellation" },
    RuleInfo { id: "tasks.cancel.outside", status: Status::Approved, kind: Kind::Uncatalogued, section: "14.10 Cancellation" },
    RuleInfo { id: "memory.value.semantics", status: Status::Approved, kind: Kind::CompileError, section: "15.1 Values" },
    RuleInfo { id: "memory.value.mutable", status: Status::Approved, kind: Kind::CompileError, section: "15.1 Values" },
    RuleInfo { id: "memory.alloc.none", status: Status::Approved, kind: Kind::CompileError, section: "15.2 Allocation and scopes" },
    RuleInfo { id: "memory.alloc.model", status: Status::Approved, kind: Kind::Uncatalogued, section: "15.2 Allocation and scopes" },
    RuleInfo { id: "memory.scope.free", status: Status::Approved, kind: Kind::Uncatalogued, section: "15.2 Allocation and scopes" },
    RuleInfo { id: "memory.scope.return", status: Status::Approved, kind: Kind::Uncatalogued, section: "15.2 Allocation and scopes" },
    RuleInfo { id: "memory.scope.lifetime", status: Status::Approved, kind: Kind::CompileError, section: "15.2 Allocation and scopes" },
    RuleInfo { id: "memory.scope.extent", status: Status::Provisional, kind: Kind::Uncatalogued, section: "15.2 Allocation and scopes" },
    RuleInfo { id: "memory.scope.captured", status: Status::Provisional, kind: Kind::Uncatalogued, section: "15.2 Allocation and scopes" },
    RuleInfo { id: "memory.reuse.in_place", status: Status::Approved, kind: Kind::Uncatalogued, section: "15.3 Reuse and copies" },
    RuleInfo { id: "memory.copy.invisible", status: Status::Approved, kind: Kind::Uncatalogued, section: "15.3 Reuse and copies" },
    RuleInfo { id: "memory.copy.cost", status: Status::Open, kind: Kind::Uncatalogued, section: "15.3 Reuse and copies" },
    RuleInfo { id: "memory.machine.region", status: Status::Approved, kind: Kind::Uncatalogued, section: "15.4 Machine memory" },
    RuleInfo { id: "memory.machine.transition", status: Status::Approved, kind: Kind::Uncatalogued, section: "15.4 Machine memory" },
    RuleInfo { id: "memory.machine.copy", status: Status::Approved, kind: Kind::Uncatalogued, section: "15.4 Machine memory" },
    RuleInfo { id: "memory.machine.count", status: Status::Approved, kind: Kind::Uncatalogued, section: "15.4 Machine memory" },
    RuleInfo { id: "memory.machine.free", status: Status::Provisional, kind: Kind::Uncatalogued, section: "15.4 Machine memory" },
    RuleInfo { id: "memory.eval.statements", status: Status::Draft, kind: Kind::Uncatalogued, section: "15.7 Evaluation" },
    RuleInfo { id: "memory.defect.definition", status: Status::Approved, kind: Kind::Defect, section: "15.8 Defects" },
    RuleInfo { id: "memory.defect.unhandled", status: Status::Approved, kind: Kind::Uncatalogued, section: "15.8 Defects" },
    RuleInfo { id: "memory.defect.overflow", status: Status::Approved, kind: Kind::Defect, section: "15.8 Defects" },
    RuleInfo { id: "memory.defect.memory", status: Status::Approved, kind: Kind::Defect, section: "15.8 Defects" },
    RuleInfo { id: "memory.defect.proven", status: Status::Provisional, kind: Kind::Uncatalogued, section: "15.8 Defects" },
    RuleInfo { id: "memory.defect.report", status: Status::Open, kind: Kind::Uncatalogued, section: "15.8 Defects" },
    RuleInfo { id: "memory.defect.explicit", status: Status::Provisional, kind: Kind::Defect, section: "15.8 Defects" },
    RuleInfo { id: "host.reach.capability", status: Status::Approved, kind: Kind::CompileError, section: "16.1 What the host provides" },
    RuleInfo { id: "host.reach.foreign", status: Status::Approved, kind: Kind::CompileError, section: "16.1 What the host provides" },
    RuleInfo { id: "host.target", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.1 What the host provides" },
    RuleInfo { id: "host.capability.names", status: Status::Provisional, kind: Kind::Uncatalogued, section: "16.1 What the host provides" },
    RuleInfo { id: "host.capability.module", status: Status::Provisional, kind: Kind::Uncatalogued, section: "16.1 What the host provides" },
    RuleInfo { id: "host.clock.capability", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.1 What the host provides" },
    RuleInfo { id: "host.clock.now", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.1 What the host provides" },
    RuleInfo { id: "host.clock.zone", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.1 What the host provides" },
    RuleInfo { id: "host.clock.wait", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.1 What the host provides" },
    RuleInfo { id: "host.clock.steady", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.1 What the host provides" },
    RuleInfo { id: "host.clock.exact_duration", status: Status::Draft, kind: Kind::Defect, section: "16.1 What the host provides" },
    RuleInfo { id: "host.clock.not_positive", status: Status::Provisional, kind: Kind::Uncatalogued, section: "16.1 What the host provides" },
    RuleInfo { id: "host.wasm", status: Status::Provisional, kind: Kind::Uncatalogued, section: "16.1 What the host provides" },
    RuleInfo { id: "host.entry.main", status: Status::Approved, kind: Kind::CompileError, section: "16.2 Entry point" },
    RuleInfo { id: "host.entry.real_handlers", status: Status::Approved, kind: Kind::CompileError, section: "16.2 Entry point" },
    RuleInfo { id: "host.entry.exit_code", status: Status::Provisional, kind: Kind::Defect, section: "16.2 Entry point" },
    RuleInfo { id: "host.entry.signature", status: Status::Approved, kind: Kind::CompileError, section: "16.2 Entry point" },
    RuleInfo { id: "host.entry.count", status: Status::Provisional, kind: Kind::CompileError, section: "16.2 Entry point" },
    RuleInfo { id: "host.entry.handler_names", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.2 Entry point" },
    RuleInfo { id: "host.entry.args", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.2 Entry point" },
    RuleInfo { id: "host.entry.server", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.2 Entry point" },
    RuleInfo { id: "host.entry.server_main", status: Status::Provisional, kind: Kind::CompileError, section: "16.2 Entry point" },
    RuleInfo { id: "host.entry.schedule", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.2 Entry point" },
    RuleInfo { id: "host.entry.requests", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.2 Entry point" },
    RuleInfo { id: "host.defect.request", status: Status::Approved, kind: Kind::Uncatalogued, section: "16.3 Defects at the host boundary" },
    RuleInfo { id: "host.defect.response", status: Status::Open, kind: Kind::Uncatalogued, section: "16.3 Defects at the host boundary" },
    RuleInfo { id: "host.run.stalled", status: Status::Provisional, kind: Kind::Defect, section: "16.3 Defects at the host boundary" },
    RuleInfo { id: "host.boundary.validation", status: Status::Open, kind: Kind::Uncatalogued, section: "16.5 Data at the boundary" },
    RuleInfo { id: "host.boundary.formats", status: Status::Provisional, kind: Kind::Uncatalogued, section: "16.5 Data at the boundary" },
    RuleInfo { id: "host.cancel.signal", status: Status::Open, kind: Kind::Uncatalogued, section: "16.6 Cancellation from outside" },
    RuleInfo { id: "prelude.contents", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.1 Contents and conventions" },
    RuleInfo { id: "prelude.no_import", status: Status::Approved, kind: Kind::CompileError, section: "17.1 Contents and conventions" },
    RuleInfo { id: "prelude.name_clash", status: Status::Provisional, kind: Kind::CompileError, section: "17.1 Contents and conventions" },
    RuleInfo { id: "prelude.library.namespace", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Conventions" },
    RuleInfo { id: "prelude.library.tables", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Conventions" },
    RuleInfo { id: "prelude.library.tiers", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Conventions" },
    RuleInfo { id: "prelude.library.function_values", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Conventions" },
    RuleInfo { id: "prelude.library.eager", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Conventions" },
    RuleInfo { id: "prelude.library.out_of_range", status: Status::Provisional, kind: Kind::Defect, section: "Conventions" },
    RuleInfo { id: "prelude.number.convert", status: Status::Provisional, kind: Kind::CompileError, section: "Conventions" },
    RuleInfo { id: "prelude.number.text", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Conventions" },
    RuleInfo { id: "prelude.number.aggregate", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Conventions" },
    RuleInfo { id: "prelude.number.clamp", status: Status::Provisional, kind: Kind::Defect, section: "Conventions" },
    RuleInfo { id: "prelude.bool.parse", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.2 Bool" },
    RuleInfo { id: "prelude.int.remainder_divisor", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.3 Int" },
    RuleInfo { id: "prelude.int.parse", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.3 Int" },
    RuleInfo { id: "prelude.int.radix", status: Status::Provisional, kind: Kind::Defect, section: "17.3 Int" },
    RuleInfo { id: "prelude.int.division", status: Status::Provisional, kind: Kind::Defect, section: "17.3 Int" },
    RuleInfo { id: "prelude.int.defects", status: Status::Provisional, kind: Kind::Defect, section: "17.3 Int" },
    RuleInfo { id: "prelude.int.bits", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.3 Int" },
    RuleInfo { id: "prelude.int.checked", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.3 Int" },
    RuleInfo { id: "prelude.int.gcd", status: Status::Provisional, kind: Kind::Defect, section: "17.3 Int" },
    RuleInfo { id: "prelude.int.empty", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.3 Int" },
    RuleInfo { id: "prelude.float.ieee", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.4 Float" },
    RuleInfo { id: "prelude.float.text", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.4 Float" },
    RuleInfo { id: "prelude.float.to_fixed", status: Status::Provisional, kind: Kind::Defect, section: "17.4 Float" },
    RuleInfo { id: "prelude.float.round", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.4 Float" },
    RuleInfo { id: "prelude.float.compare", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.4 Float" },
    RuleInfo { id: "prelude.float.convert", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.4 Float" },
    RuleInfo { id: "prelude.float.aggregate", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.4 Float" },
    RuleInfo { id: "prelude.decimal.text", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.5 Decimal" },
    RuleInfo { id: "prelude.decimal.round", status: Status::Provisional, kind: Kind::Defect, section: "17.5 Decimal" },
    RuleInfo { id: "prelude.decimal.compare", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.5 Decimal" },
    RuleInfo { id: "prelude.decimal.convert", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.5 Decimal" },
    RuleInfo { id: "prelude.decimal.scale", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.5 Decimal" },
    RuleInfo { id: "prelude.decimal.power", status: Status::Provisional, kind: Kind::Defect, section: "17.5 Decimal" },
    RuleInfo { id: "prelude.decimal.empty", status: Status::Provisional, kind: Kind::Defect, section: "17.5 Decimal" },
    RuleInfo { id: "prelude.string.functions", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.code_points", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.character", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.scalar", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.order", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.case", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.ranges", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.empty_part", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.split", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.white_space", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.classes", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.string.pad", status: Status::Provisional, kind: Kind::Defect, section: "17.6 String" },
    RuleInfo { id: "prelude.string.unicode", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.6 String" },
    RuleInfo { id: "prelude.option.functions", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.7 Option" },
    RuleInfo { id: "prelude.option.no_expect", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.7 Option" },
    RuleInfo { id: "prelude.option.all", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.7 Option" },
    RuleInfo { id: "prelude.result.all", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.8 Result" },
    RuleInfo { id: "prelude.result.or_fail", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.8 Result" },
    RuleInfo { id: "prelude.result.partition", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.8 Result" },
    RuleInfo { id: "prelude.array.get_signature", status: Status::Provisional, kind: Kind::CompileError, section: "Order" },
    RuleInfo { id: "prelude.array.empty", status: Status::Provisional, kind: Kind::CompileError, section: "Order" },
    RuleInfo { id: "prelude.array.map", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.reduce", status: Status::Approved, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.signatures", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.functions", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.index", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.clamp", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.range", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.unfold", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.reduce_order", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.each", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.equality", status: Status::Provisional, kind: Kind::CompileError, section: "Order" },
    RuleInfo { id: "prelude.array.groups", status: Status::Provisional, kind: Kind::Defect, section: "Order" },
    RuleInfo { id: "prelude.array.keys", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.sort", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.sort_by", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.array.extremes", status: Status::Provisional, kind: Kind::Uncatalogued, section: "Order" },
    RuleInfo { id: "prelude.map.empty", status: Status::Provisional, kind: Kind::CompileError, section: "17.10 Map" },
    RuleInfo { id: "prelude.map.functions", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.10 Map" },
    RuleInfo { id: "prelude.map.order", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.10 Map" },
    RuleInfo { id: "prelude.map.update", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.10 Map" },
    RuleInfo { id: "prelude.map.merge", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.10 Map" },
    RuleInfo { id: "prelude.set.functions", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.11 Set" },
    RuleInfo { id: "prelude.set.order", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.11 Set" },
    RuleInfo { id: "prelude.ordering.type", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.12 Ordering and result records" },
    RuleInfo { id: "prelude.ordering.compare", status: Status::Provisional, kind: Kind::CompileError, section: "17.12 Ordering and result records" },
    RuleInfo { id: "prelude.ordering.compare_functions", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.12 Ordering and result records" },
    RuleInfo { id: "prelude.records.tuples", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.12 Ordering and result records" },
    RuleInfo { id: "prelude.nonzero.signature", status: Status::Provisional, kind: Kind::CompileError, section: "17.13 NonZero" },
    RuleInfo { id: "prelude.nonzero.value", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.13 NonZero" },
    RuleInfo { id: "prelude.time.temporal", status: Status::Approved, kind: Kind::Uncatalogued, section: "Model" },
    RuleInfo { id: "prelude.time.types", status: Status::Approved, kind: Kind::Uncatalogued, section: "Model" },
    RuleInfo { id: "prelude.time.iso_calendar", status: Status::Approved, kind: Kind::Uncatalogued, section: "Model" },
    RuleInfo { id: "prelude.time.names", status: Status::Approved, kind: Kind::Uncatalogued, section: "Model" },
    RuleInfo { id: "prelude.time.fields", status: Status::Approved, kind: Kind::CompileError, section: "Model" },
    RuleInfo { id: "prelude.time.range", status: Status::Approved, kind: Kind::Defect, section: "Model" },
    RuleInfo { id: "prelude.time.defect", status: Status::Approved, kind: Kind::Defect, section: "Model" },
    RuleInfo { id: "prelude.time.no_options", status: Status::Approved, kind: Kind::Uncatalogued, section: "Fixed options" },
    RuleInfo { id: "prelude.time.constrain", status: Status::Approved, kind: Kind::Uncatalogued, section: "Fixed options" },
    RuleInfo { id: "prelude.time.compatible", status: Status::Approved, kind: Kind::Uncatalogued, section: "Fixed options" },
    RuleInfo { id: "prelude.time.from", status: Status::Approved, kind: Kind::Uncatalogued, section: "Text" },
    RuleInfo { id: "prelude.time.text", status: Status::Approved, kind: Kind::Uncatalogued, section: "Text" },
    RuleInfo { id: "prelude.time_zone.from", status: Status::Approved, kind: Kind::Uncatalogued, section: "Time zones" },
    RuleInfo { id: "prelude.time_zone.rules", status: Status::Approved, kind: Kind::Uncatalogued, section: "Time zones" },
    RuleInfo { id: "prelude.time_zone.offset", status: Status::Draft, kind: Kind::Uncatalogued, section: "Time zones" },
    RuleInfo { id: "prelude.time_zone.id", status: Status::Draft, kind: Kind::Uncatalogued, section: "Time zones" },
    RuleInfo { id: "prelude.duration.units", status: Status::Approved, kind: Kind::CompileError, section: "Durations" },
    RuleInfo { id: "prelude.duration.add", status: Status::Approved, kind: Kind::Defect, section: "Durations" },
    RuleInfo { id: "prelude.duration.fields", status: Status::Approved, kind: Kind::Uncatalogued, section: "Durations" },
    RuleInfo { id: "prelude.duration.more", status: Status::Draft, kind: Kind::Uncatalogued, section: "Durations" },
    RuleInfo { id: "prelude.date.operations", status: Status::Approved, kind: Kind::Uncatalogued, section: "Dates" },
    RuleInfo { id: "prelude.date.add", status: Status::Approved, kind: Kind::Uncatalogued, section: "Dates" },
    RuleInfo { id: "prelude.date.until", status: Status::Approved, kind: Kind::Uncatalogued, section: "Dates" },
    RuleInfo { id: "prelude.date.to_zoned", status: Status::Approved, kind: Kind::Uncatalogued, section: "Dates" },
    RuleInfo { id: "prelude.date.fields", status: Status::Approved, kind: Kind::Uncatalogued, section: "Dates" },
    RuleInfo { id: "prelude.date.more_fields", status: Status::Draft, kind: Kind::Uncatalogued, section: "Dates" },
    RuleInfo { id: "prelude.date.more", status: Status::Draft, kind: Kind::Uncatalogued, section: "Dates" },
    RuleInfo { id: "prelude.time_of_day.fields", status: Status::Approved, kind: Kind::Uncatalogued, section: "Times" },
    RuleInfo { id: "prelude.time_of_day.operations", status: Status::Draft, kind: Kind::Uncatalogued, section: "Times" },
    RuleInfo { id: "prelude.date_time.operations", status: Status::Approved, kind: Kind::Uncatalogued, section: "Date and time" },
    RuleInfo { id: "prelude.date_time.fields", status: Status::Approved, kind: Kind::Uncatalogued, section: "Date and time" },
    RuleInfo { id: "prelude.date_time.more", status: Status::Draft, kind: Kind::Uncatalogued, section: "Date and time" },
    RuleInfo { id: "prelude.zoned.operations", status: Status::Approved, kind: Kind::Uncatalogued, section: "Zoned date and time" },
    RuleInfo { id: "prelude.zoned.add", status: Status::Approved, kind: Kind::Uncatalogued, section: "Zoned date and time" },
    RuleInfo { id: "prelude.zoned.with_time_zone", status: Status::Approved, kind: Kind::Uncatalogued, section: "Zoned date and time" },
    RuleInfo { id: "prelude.zoned.start_of_day", status: Status::Approved, kind: Kind::Uncatalogued, section: "Zoned date and time" },
    RuleInfo { id: "prelude.zoned.from", status: Status::Approved, kind: Kind::Uncatalogued, section: "Zoned date and time" },
    RuleInfo { id: "prelude.zoned.fields", status: Status::Approved, kind: Kind::Uncatalogued, section: "Zoned date and time" },
    RuleInfo { id: "prelude.zoned.more", status: Status::Draft, kind: Kind::Uncatalogued, section: "Zoned date and time" },
    RuleInfo { id: "prelude.instant.operations", status: Status::Approved, kind: Kind::Uncatalogued, section: "Instants" },
    RuleInfo { id: "prelude.instant.add", status: Status::Approved, kind: Kind::Defect, section: "Instants" },
    RuleInfo { id: "prelude.instant.until", status: Status::Approved, kind: Kind::Uncatalogued, section: "Instants" },
    RuleInfo { id: "prelude.instant.more", status: Status::Draft, kind: Kind::Uncatalogued, section: "Instants" },
    RuleInfo { id: "prelude.year_month.operations", status: Status::Draft, kind: Kind::Uncatalogued, section: "Years and months, months and days" },
    RuleInfo { id: "prelude.month_day.operations", status: Status::Draft, kind: Kind::Uncatalogued, section: "Years and months, months and days" },
    RuleInfo { id: "prelude.time.later", status: Status::Draft, kind: Kind::Uncatalogued, section: "Later" },
    RuleInfo { id: "prelude.time.compare", status: Status::Provisional, kind: Kind::Defect, section: "Compare functions" },
    RuleInfo { id: "prelude.exit_code", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.15 ExitCode" },
    RuleInfo { id: "prelude.exit_code.functions", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.15 ExitCode" },
    RuleInfo { id: "prelude.machine.type", status: Status::Approved, kind: Kind::Uncatalogued, section: "17.16 Machines, snapshots, addresses and tasks" },
    RuleInfo { id: "prelude.machine_values.functions", status: Status::Provisional, kind: Kind::Uncatalogued, section: "17.16 Machines, snapshots, addresses and tasks" },
    RuleInfo { id: "prelude.tasks.operations", status: Status::Approved, kind: Kind::Uncatalogued, section: "17.16 Machines, snapshots, addresses and tasks" },
    RuleInfo { id: "prelude.build.module", status: Status::Approved, kind: Kind::Uncatalogued, section: "17.17 Build types" },
    RuleInfo { id: "prelude.build.types", status: Status::Approved, kind: Kind::Uncatalogued, section: "17.17 Build types" },
    RuleInfo { id: "host.test.principles", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.1 Principles and kinds" },
    RuleInfo { id: "host.test.kinds", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.1 Principles and kinds" },
    RuleInfo { id: "host.test.form", status: Status::Approved, kind: Kind::CompileError, section: "18.2 Test files and forms" },
    RuleInfo { id: "host.test.integration", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.2 Test files and forms" },
    RuleInfo { id: "host.test.forms", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.2 Test files and forms" },
    RuleInfo { id: "host.test.real_handlers", status: Status::Approved, kind: Kind::CompileError, section: "18.2 Test files and forms" },
    RuleInfo { id: "host.test.check_required", status: Status::Approved, kind: Kind::CompileError, section: "18.3 Checks" },
    RuleInfo { id: "host.test.no_match", status: Status::Approved, kind: Kind::CompileError, section: "18.3 Checks" },
    RuleInfo { id: "host.test.checks", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.3 Checks" },
    RuleInfo { id: "host.test.no_bool_check", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.3 Checks" },
    RuleInfo { id: "host.test.failure_scope", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.3 Checks" },
    RuleInfo { id: "host.test.any_failure", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.3 Checks" },
    RuleInfo { id: "host.test.fakes_replace", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.4 Fakes" },
    RuleInfo { id: "host.test.fakes", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.4 Fakes" },
    RuleInfo { id: "host.test.outcomes", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.4 Fakes" },
    RuleInfo { id: "host.test.fake_clock", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.4 Fakes" },
    RuleInfo { id: "host.test.fake_clock_form", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.4 Fakes" },
    RuleInfo { id: "host.test.suite", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.5 Suites" },
    RuleInfo { id: "host.test.check_placement", status: Status::Provisional, kind: Kind::CompileError, section: "18.5 Suites" },
    RuleInfo { id: "host.test.suite_parameters", status: Status::Provisional, kind: Kind::CompileError, section: "18.5 Suites" },
    RuleInfo { id: "host.test.check_suite", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.5 Suites" },
    RuleInfo { id: "host.test.machines", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.6 Machines" },
    RuleInfo { id: "host.test.settle", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.6 Machines" },
    RuleInfo { id: "host.test.property", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.7 Property tests" },
    RuleInfo { id: "host.test.generation", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.7 Property tests" },
    RuleInfo { id: "host.test.property_runs", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.7 Property tests" },
    RuleInfo { id: "host.test.run", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.8 Running tests and reports" },
    RuleInfo { id: "host.test.run_options", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.8 Running tests and reports" },
    RuleInfo { id: "host.test.report", status: Status::Approved, kind: Kind::Uncatalogued, section: "18.8 Running tests and reports" },
    RuleInfo { id: "host.test.expect_failure", status: Status::Provisional, kind: Kind::Uncatalogued, section: "18.9 Standard checks" },
    RuleInfo { id: "host.test.expect_api", status: Status::Provisional, kind: Kind::Uncatalogued, section: "18.9 Standard checks" },
    RuleInfo { id: "host.test.expect_ordered", status: Status::Provisional, kind: Kind::CompileError, section: "18.9 Standard checks" },
    RuleInfo { id: "library.standard.modules", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.1 Standard modules and host capabilities" },
    RuleInfo { id: "library.standard.conventions", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.1 Standard modules and host capabilities" },
    RuleInfo { id: "host.module.contents", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.1 Standard modules and host capabilities" },
    RuleInfo { id: "host.native.handlers", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.1 Standard modules and host capabilities" },
    RuleInfo { id: "host.fake.handlers", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.1 Standard modules and host capabilities" },
    RuleInfo { id: "host.operation.generic", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.1 Standard modules and host capabilities" },
    RuleInfo { id: "host.text.invalid_utf8", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.1 Standard modules and host capabilities" },
    RuleInfo { id: "host.console.operations", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.2 Console" },
    RuleInfo { id: "host.console.no_fail", status: Status::Provisional, kind: Kind::Defect, section: "19.2 Console" },
    RuleInfo { id: "host.console.read_line", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.2 Console" },
    RuleInfo { id: "host.console.fake", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.2 Console" },
    RuleInfo { id: "host.args.operations", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.3 Args and Env" },
    RuleInfo { id: "host.env.operations", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.3 Args and Env" },
    RuleInfo { id: "host.env.no_set", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.3 Args and Env" },
    RuleInfo { id: "host.args.fake", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.3 Args and Env" },
    RuleInfo { id: "host.fs.operations", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.4 Fs" },
    RuleInfo { id: "host.fs.paths", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.4 Fs" },
    RuleInfo { id: "host.fs.text", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.4 Fs" },
    RuleInfo { id: "host.fs.lines", status: Status::Provisional, kind: Kind::Defect, section: "19.4 Fs" },
    RuleInfo { id: "host.fs.write_handles", status: Status::Provisional, kind: Kind::Defect, section: "19.4 Fs" },
    RuleInfo { id: "host.fs.handles", status: Status::Provisional, kind: Kind::CompileError, section: "19.4 Fs" },
    RuleInfo { id: "host.fs.info", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.4 Fs" },
    RuleInfo { id: "host.fs.directories", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.4 Fs" },
    RuleInfo { id: "host.fs.fake", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.4 Fs" },
    RuleInfo { id: "host.http.module", status: Status::Provisional, kind: Kind::CompileError, section: "19.5 Http" },
    RuleInfo { id: "host.http.operations", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.5 Http" },
    RuleInfo { id: "host.http.status", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.5 Http" },
    RuleInfo { id: "host.http.headers", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.5 Http" },
    RuleInfo { id: "host.http.request", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.5 Http" },
    RuleInfo { id: "host.http.client", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.5 Http" },
    RuleInfo { id: "host.http.time_limit", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.5 Http" },
    RuleInfo { id: "host.http.serve", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.5 Http" },
    RuleInfo { id: "host.http.url", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.5 Http" },
    RuleInfo { id: "host.http.fake", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.5 Http" },
    RuleInfo { id: "host.net.purpose", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.6 Net and Bytes" },
    RuleInfo { id: "host.net.operations", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.6 Net and Bytes" },
    RuleInfo { id: "host.net.handles", status: Status::Provisional, kind: Kind::Defect, section: "19.6 Net and Bytes" },
    RuleInfo { id: "host.net.tls", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.6 Net and Bytes" },
    RuleInfo { id: "host.net.receive", status: Status::Provisional, kind: Kind::Defect, section: "19.6 Net and Bytes" },
    RuleInfo { id: "host.net.server", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.6 Net and Bytes" },
    RuleInfo { id: "host.net.fake", status: Status::Open, kind: Kind::Uncatalogued, section: "19.6 Net and Bytes" },
    RuleInfo { id: "host.bytes.type", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.6 Net and Bytes" },
    RuleInfo { id: "host.bytes.functions", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.6 Net and Bytes" },
    RuleInfo { id: "host.bytes.integers", status: Status::Provisional, kind: Kind::Defect, section: "19.6 Net and Bytes" },
    RuleInfo { id: "host.random.operations", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.7 Random" },
    RuleInfo { id: "host.random.range", status: Status::Provisional, kind: Kind::Defect, section: "19.7 Random" },
    RuleInfo { id: "host.random.native", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.7 Random" },
    RuleInfo { id: "host.random.fake", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.7 Random" },
    RuleInfo { id: "json.module", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.9 JSON" },
    RuleInfo { id: "json.tree", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.9 JSON" },
    RuleInfo { id: "json.parse.failure", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.9 JSON" },
    RuleInfo { id: "json.encode", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.9 JSON" },
    RuleInfo { id: "json.read", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.9 JSON" },
    RuleInfo { id: "json.codec", status: Status::Provisional, kind: Kind::CompileError, section: "19.9 JSON" },
    RuleInfo { id: "json.codec.shape", status: Status::Provisional, kind: Kind::CompileError, section: "19.9 JSON" },
    RuleInfo { id: "json.codec.decode", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.9 JSON" },
    RuleInfo { id: "json.codec.unknown_fields", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.9 JSON" },
    RuleInfo { id: "json.codec.opaque", status: Status::Provisional, kind: Kind::CompileError, section: "19.9 JSON" },
    RuleInfo { id: "json.codec.no_rename", status: Status::Provisional, kind: Kind::Uncatalogued, section: "19.9 JSON" },
];
pub mod bindings {
    pub mod block {
        pub const DROP: crate::RuleId = crate::RuleId::from_index(362);
        pub const EMPTY: crate::RuleId = crate::RuleId::from_index(365);
        pub const FAIL: crate::RuleId = crate::RuleId::from_index(355);
        pub const ONLY: crate::RuleId = crate::RuleId::from_index(359);
        pub const TERMINATOR: crate::RuleId = crate::RuleId::from_index(360);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(357);
        pub const UNIT: crate::RuleId = crate::RuleId::from_index(361);
        pub const USES: crate::RuleId = crate::RuleId::from_index(358);
        pub const VALUE: crate::RuleId = crate::RuleId::from_index(353);
        pub mod fail {
            pub const TYPE: crate::RuleId = crate::RuleId::from_index(356);
        }
        pub mod r#return {
            pub const LAST: crate::RuleId = crate::RuleId::from_index(354);
        }
    }
    pub mod constant {
        pub const COMPILE_TIME: crate::RuleId = crate::RuleId::from_index(368);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(366);
        pub const VALUE: crate::RuleId = crate::RuleId::from_index(367);
    }
    pub mod r#let {
        pub const FORM: crate::RuleId = crate::RuleId::from_index(349);
        pub const IMMUTABLE: crate::RuleId = crate::RuleId::from_index(350);
        pub const NOTYPE: crate::RuleId = crate::RuleId::from_index(351);
        pub const PATTERN: crate::RuleId = crate::RuleId::from_index(352);
    }
    pub mod r#match {
        pub const STATEMENT: crate::RuleId = crate::RuleId::from_index(363);
    }
    pub mod with {
        pub const STATEMENT: crate::RuleId = crate::RuleId::from_index(364);
    }
}
pub mod capabilities {
    pub mod call {
        pub const QUALIFIED: crate::RuleId = crate::RuleId::from_index(466);
        pub const WAITS: crate::RuleId = crate::RuleId::from_index(467);
    }
    pub mod capability {
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(454);
        pub const SOURCES: crate::RuleId = crate::RuleId::from_index(455);
    }
    pub mod cleanup {
        pub const DEFECT: crate::RuleId = crate::RuleId::from_index(499);
        pub const NEEDS: crate::RuleId = crate::RuleId::from_index(493);
        pub const NO_FAIL: crate::RuleId = crate::RuleId::from_index(494);
        pub const ONLY_HANDLERS: crate::RuleId = crate::RuleId::from_index(496);
        pub const ORDER: crate::RuleId = crate::RuleId::from_index(498);
        pub const RUNS: crate::RuleId = crate::RuleId::from_index(492);
        pub const SETUP_FAILED: crate::RuleId = crate::RuleId::from_index(497);
        pub const UNIT: crate::RuleId = crate::RuleId::from_index(495);
    }
    pub mod effect {
        pub const FAILS: crate::RuleId = crate::RuleId::from_index(459);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(456);
        pub const GENERIC: crate::RuleId = crate::RuleId::from_index(462);
        pub const ONLY_FAILURES: crate::RuleId = crate::RuleId::from_index(460);
        pub const OPERATION: crate::RuleId = crate::RuleId::from_index(457);
        pub const SIGNATURE: crate::RuleId = crate::RuleId::from_index(458);
    }
    pub mod group {
        pub const FORM: crate::RuleId = crate::RuleId::from_index(513);
        pub const INSTALL: crate::RuleId = crate::RuleId::from_index(515);
        pub const NEEDS: crate::RuleId = crate::RuleId::from_index(517);
        pub const NOT_EMPTY: crate::RuleId = crate::RuleId::from_index(514);
        pub const TRY: crate::RuleId = crate::RuleId::from_index(516);
    }
    pub mod handler {
        pub const BODY_ORDER: crate::RuleId = crate::RuleId::from_index(476);
        pub const COMPLETE: crate::RuleId = crate::RuleId::from_index(485);
        pub const FAILS: crate::RuleId = crate::RuleId::from_index(481);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(475);
        pub const MACHINE_IN_SETUP: crate::RuleId = crate::RuleId::from_index(484);
        pub const MACHINE_START: crate::RuleId = crate::RuleId::from_index(483);
        pub const NEEDS: crate::RuleId = crate::RuleId::from_index(479);
        pub const NOT_SELF: crate::RuleId = crate::RuleId::from_index(480);
        pub const OPERATION_ARITY: crate::RuleId = crate::RuleId::from_index(487);
        pub const OPERATION_BODY: crate::RuleId = crate::RuleId::from_index(489);
        pub const OPERATION_FAILS: crate::RuleId = crate::RuleId::from_index(490);
        pub const OPERATION_TYPES: crate::RuleId = crate::RuleId::from_index(486);
        pub const PARAMETER_NAMES: crate::RuleId = crate::RuleId::from_index(488);
        pub const RETURNS_ONCE: crate::RuleId = crate::RuleId::from_index(491);
        pub const SETUP: crate::RuleId = crate::RuleId::from_index(477);
        pub const SETUP_STATEMENTS: crate::RuleId = crate::RuleId::from_index(478);
        pub const STATELESS: crate::RuleId = crate::RuleId::from_index(482);
    }
    pub mod lambda {
        pub const ESCAPE: crate::RuleId = crate::RuleId::from_index(519);
        pub const ESCAPE_CHECK: crate::RuleId = crate::RuleId::from_index(521);
        pub const RECEIVER: crate::RuleId = crate::RuleId::from_index(518);
        pub const TASKS: crate::RuleId = crate::RuleId::from_index(520);
    }
    pub mod main {
        pub const FAKES: crate::RuleId = crate::RuleId::from_index(522);
    }
    pub mod needs {
        pub const COMPLETE: crate::RuleId = crate::RuleId::from_index(463);
        pub const TRANSITIVE: crate::RuleId = crate::RuleId::from_index(465);
        pub const USED: crate::RuleId = crate::RuleId::from_index(464);
    }
    pub mod operation {
        pub const GENERIC: crate::RuleId = crate::RuleId::from_index(461);
    }
    pub mod tag {
        pub const DECLARE: crate::RuleId = crate::RuleId::from_index(471);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(469);
        pub const INSTALL: crate::RuleId = crate::RuleId::from_index(472);
        pub const LISTED: crate::RuleId = crate::RuleId::from_index(470);
        pub const MIXED: crate::RuleId = crate::RuleId::from_index(474);
        pub const ONE_PER_WITH: crate::RuleId = crate::RuleId::from_index(473);
        pub const PURPOSE: crate::RuleId = crate::RuleId::from_index(468);
    }
    pub mod with {
        pub const BLOCK: crate::RuleId = crate::RuleId::from_index(501);
        pub const BLOCK_VALUE: crate::RuleId = crate::RuleId::from_index(510);
        pub const FAILS: crate::RuleId = crate::RuleId::from_index(507);
        pub const FAILS_FORM: crate::RuleId = crate::RuleId::from_index(508);
        pub const HANDLER_NEEDS: crate::RuleId = crate::RuleId::from_index(506);
        pub const PLACEMENT: crate::RuleId = crate::RuleId::from_index(511);
        pub const PROVIDES: crate::RuleId = crate::RuleId::from_index(505);
        pub const REGION: crate::RuleId = crate::RuleId::from_index(504);
        pub const SAME_CAPABILITY: crate::RuleId = crate::RuleId::from_index(509);
        pub const SETUP: crate::RuleId = crate::RuleId::from_index(503);
        pub const STATEMENT: crate::RuleId = crate::RuleId::from_index(500);
        pub const STATEMENT_CLEANUP: crate::RuleId = crate::RuleId::from_index(502);
        pub const UNUSED: crate::RuleId = crate::RuleId::from_index(512);
    }
}
pub mod expressions {
    pub mod arithmetic {
        pub const BRAND: crate::RuleId = crate::RuleId::from_index(302);
        pub const BRAND_INNER: crate::RuleId = crate::RuleId::from_index(304);
        pub const BRAND_LIMITS: crate::RuleId = crate::RuleId::from_index(303);
        pub const DIVISOR: crate::RuleId = crate::RuleId::from_index(297);
        pub const FLOAT: crate::RuleId = crate::RuleId::from_index(300);
        pub const INT_DIVISION: crate::RuleId = crate::RuleId::from_index(301);
        pub const NEGATE_OVERFLOW: crate::RuleId = crate::RuleId::from_index(299);
        pub const NONZERO: crate::RuleId = crate::RuleId::from_index(305);
        pub const NO_REMAINDER: crate::RuleId = crate::RuleId::from_index(298);
        pub const OPERATORS: crate::RuleId = crate::RuleId::from_index(294);
        pub const RESULT_TYPE: crate::RuleId = crate::RuleId::from_index(296);
        pub const SAME_TYPE: crate::RuleId = crate::RuleId::from_index(295);
        pub const STRINGS: crate::RuleId = crate::RuleId::from_index(306);
    }
    pub mod call {
        pub const BARE: crate::RuleId = crate::RuleId::from_index(327);
        pub const FUNCTION_VALUE: crate::RuleId = crate::RuleId::from_index(329);
        pub const NO_DOT_CALL: crate::RuleId = crate::RuleId::from_index(328);
        pub const POSITIONAL: crate::RuleId = crate::RuleId::from_index(325);
        pub const QUALIFIED: crate::RuleId = crate::RuleId::from_index(326);
    }
    pub mod comparison {
        pub const COLLECTIONS: crate::RuleId = crate::RuleId::from_index(312);
        pub const DURATION_ORDER: crate::RuleId = crate::RuleId::from_index(317);
        pub const EQUALITY: crate::RuleId = crate::RuleId::from_index(310);
        pub const FUNCTIONS: crate::RuleId = crate::RuleId::from_index(313);
        pub const FUNCTION_FIELDS: crate::RuleId = crate::RuleId::from_index(314);
        pub const MORE_ORDERING: crate::RuleId = crate::RuleId::from_index(320);
        pub const NAN: crate::RuleId = crate::RuleId::from_index(319);
        pub const OPERATORS: crate::RuleId = crate::RuleId::from_index(307);
        pub const ORDERING: crate::RuleId = crate::RuleId::from_index(315);
        pub const RESULT: crate::RuleId = crate::RuleId::from_index(308);
        pub const SAME_TYPE: crate::RuleId = crate::RuleId::from_index(309);
        pub const STRING_ORDER: crate::RuleId = crate::RuleId::from_index(318);
        pub const TIME_ORDER: crate::RuleId = crate::RuleId::from_index(316);
        pub const VARIANTS: crate::RuleId = crate::RuleId::from_index(311);
    }
    pub mod field {
        pub const BRAND: crate::RuleId = crate::RuleId::from_index(331);
        pub const RECORD: crate::RuleId = crate::RuleId::from_index(330);
        pub const SUM: crate::RuleId = crate::RuleId::from_index(332);
    }
    pub mod form {
        pub const NO_INDEX: crate::RuleId = crate::RuleId::from_index(286);
        pub const PARENTHESES: crate::RuleId = crate::RuleId::from_index(287);
        pub const VALUE: crate::RuleId = crate::RuleId::from_index(285);
    }
    pub mod function {
        pub const CAPTURE: crate::RuleId = crate::RuleId::from_index(343);
        pub const EFFECTS: crate::RuleId = crate::RuleId::from_index(344);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(340);
        pub const INFERENCE_FAILS: crate::RuleId = crate::RuleId::from_index(342);
        pub const INFERRED: crate::RuleId = crate::RuleId::from_index(341);
    }
    pub mod interpolation {
        pub const OTHER_TYPES: crate::RuleId = crate::RuleId::from_index(339);
    }
    pub mod logic {
        pub const BOOL: crate::RuleId = crate::RuleId::from_index(322);
        pub const NO_MIXING: crate::RuleId = crate::RuleId::from_index(323);
        pub const OPERATORS: crate::RuleId = crate::RuleId::from_index(321);
        pub const SHORT_CIRCUIT: crate::RuleId = crate::RuleId::from_index(324);
    }
    pub mod order {
        pub const FAILURE: crate::RuleId = crate::RuleId::from_index(347);
        pub const OPERANDS: crate::RuleId = crate::RuleId::from_index(346);
        pub const PIPE: crate::RuleId = crate::RuleId::from_index(345);
    }
    pub mod pipe {
        pub const HEAD: crate::RuleId = crate::RuleId::from_index(338);
        pub const PLACEHOLDER: crate::RuleId = crate::RuleId::from_index(335);
        pub const PLACEHOLDER_DEPTH: crate::RuleId = crate::RuleId::from_index(337);
        pub const PLACEHOLDER_OUTSIDE: crate::RuleId = crate::RuleId::from_index(336);
        pub const STEPS: crate::RuleId = crate::RuleId::from_index(333);
        pub const TWO_STEPS: crate::RuleId = crate::RuleId::from_index(334);
    }
    pub mod precedence {
        pub const AND_OR: crate::RuleId = crate::RuleId::from_index(293);
        pub const ASSOCIATIVITY: crate::RuleId = crate::RuleId::from_index(289);
        pub const CHAINED_COMPARISON: crate::RuleId = crate::RuleId::from_index(290);
        pub const LAMBDA_BODY: crate::RuleId = crate::RuleId::from_index(291);
        pub const PIPE_STEP: crate::RuleId = crate::RuleId::from_index(292);
        pub const TABLE: crate::RuleId = crate::RuleId::from_index(288);
    }
    pub mod statement {
        pub const UNIT_CALL: crate::RuleId = crate::RuleId::from_index(348);
    }
}
pub mod failures {
    pub mod builtin {
        pub const TEMPORAL: crate::RuleId = crate::RuleId::from_index(573);
        pub const TIMED_OUT: crate::RuleId = crate::RuleId::from_index(572);
        pub const TYPES: crate::RuleId = crate::RuleId::from_index(571);
    }
    pub mod catch {
        pub const ALL: crate::RuleId = crate::RuleId::from_index(547);
        pub const BLOCK: crate::RuleId = crate::RuleId::from_index(551);
        pub const ERROR_TYPE: crate::RuleId = crate::RuleId::from_index(548);
        pub const NOTHING: crate::RuleId = crate::RuleId::from_index(553);
        pub const REST: crate::RuleId = crate::RuleId::from_index(550);
        pub const RESULT: crate::RuleId = crate::RuleId::from_index(546);
        pub const SOME: crate::RuleId = crate::RuleId::from_index(549);
        pub const UNKNOWN: crate::RuleId = crate::RuleId::from_index(552);
    }
    pub mod defect {
        pub const LIST: crate::RuleId = crate::RuleId::from_index(570);
    }
    pub mod elsewhere {
        pub const CLEANUP: crate::RuleId = crate::RuleId::from_index(569);
        pub const MACHINE: crate::RuleId = crate::RuleId::from_index(568);
        pub const NONE: crate::RuleId = crate::RuleId::from_index(567);
    }
    pub mod fail {
        pub const FORM: crate::RuleId = crate::RuleId::from_index(532);
        pub const NEVER: crate::RuleId = crate::RuleId::from_index(533);
        pub const UNREACHABLE: crate::RuleId = crate::RuleId::from_index(534);
    }
    pub mod fails {
        pub const COMPLETE: crate::RuleId = crate::RuleId::from_index(529);
        pub const NO_UNION: crate::RuleId = crate::RuleId::from_index(531);
        pub const USED: crate::RuleId = crate::RuleId::from_index(530);
    }
    pub mod generic {
        pub const FILL: crate::RuleId = crate::RuleId::from_index(561);
        pub const PARAM: crate::RuleId = crate::RuleId::from_index(560);
        pub const REPORT: crate::RuleId = crate::RuleId::from_index(563);
        pub const UNION: crate::RuleId = crate::RuleId::from_index(562);
    }
    pub mod handle {
        pub const ONLY_CATCH: crate::RuleId = crate::RuleId::from_index(545);
    }
    pub mod keyword {
        pub const SCOPE: crate::RuleId = crate::RuleId::from_index(539);
    }
    pub mod lambda {
        pub const NO_FAIL: crate::RuleId = crate::RuleId::from_index(564);
        pub const RECEIVER: crate::RuleId = crate::RuleId::from_index(565);
        pub const USER_FUNCTIONS: crate::RuleId = crate::RuleId::from_index(566);
    }
    pub mod outcome {
        pub const ABSENCE: crate::RuleId = crate::RuleId::from_index(524);
        pub const DEFECT: crate::RuleId = crate::RuleId::from_index(525);
        pub const FAILURE: crate::RuleId = crate::RuleId::from_index(523);
    }
    pub mod refail {
        pub const FORM: crate::RuleId = crate::RuleId::from_index(559);
    }
    pub mod result {
        pub const DATA: crate::RuleId = crate::RuleId::from_index(554);
    }
    pub mod r#try {
        pub const CAN_FAIL: crate::RuleId = crate::RuleId::from_index(536);
        pub const ELSE: crate::RuleId = crate::RuleId::from_index(544);
        pub const EXTRA: crate::RuleId = crate::RuleId::from_index(542);
        pub const MARKED: crate::RuleId = crate::RuleId::from_index(535);
        pub const ONE_CALL: crate::RuleId = crate::RuleId::from_index(538);
        pub const ONE_PER_STATEMENT: crate::RuleId = crate::RuleId::from_index(540);
        pub const PASSES_ON: crate::RuleId = crate::RuleId::from_index(537);
        pub const PIPE: crate::RuleId = crate::RuleId::from_index(541);
        pub const PRECEDENCE: crate::RuleId = crate::RuleId::from_index(543);
    }
    pub mod r#type {
        pub const ONLY_SUM: crate::RuleId = crate::RuleId::from_index(527);
        pub const ROLE: crate::RuleId = crate::RuleId::from_index(528);
        pub const SUM: crate::RuleId = crate::RuleId::from_index(526);
    }
    pub mod union {
        pub const FAIL: crate::RuleId = crate::RuleId::from_index(558);
        pub const IDENTITY: crate::RuleId = crate::RuleId::from_index(557);
        pub const MEMBERS: crate::RuleId = crate::RuleId::from_index(556);
        pub const WHERE: crate::RuleId = crate::RuleId::from_index(555);
    }
}
pub mod functions {
    pub mod body {
        pub const BLOCK: crate::RuleId = crate::RuleId::from_index(442);
        pub const RETURN_TYPE: crate::RuleId = crate::RuleId::from_index(444);
        pub const UNIT: crate::RuleId = crate::RuleId::from_index(443);
    }
    pub mod declaration {
        pub const ANNOTATED: crate::RuleId = crate::RuleId::from_index(429);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(428);
        pub const NESTED: crate::RuleId = crate::RuleId::from_index(431);
        pub const NO_OVERLOADING: crate::RuleId = crate::RuleId::from_index(430);
    }
    pub mod lines {
        pub const ONLY_WHEN_NEEDED: crate::RuleId = crate::RuleId::from_index(433);
        pub const ORDER_IN_LINE: crate::RuleId = crate::RuleId::from_index(434);
        pub const POSITION: crate::RuleId = crate::RuleId::from_index(432);
    }
    pub mod namespace {
        pub const DECLARE: crate::RuleId = crate::RuleId::from_index(435);
        pub const OTHER_KINDS: crate::RuleId = crate::RuleId::from_index(438);
        pub const OWNER_MODULE: crate::RuleId = crate::RuleId::from_index(437);
        pub const PARAMETERS: crate::RuleId = crate::RuleId::from_index(436);
    }
    pub mod parameter {
        pub const FORM: crate::RuleId = crate::RuleId::from_index(439);
        pub const NO_PATTERNS: crate::RuleId = crate::RuleId::from_index(441);
        pub const REQUIRED: crate::RuleId = crate::RuleId::from_index(440);
    }
    pub mod recursion {
        pub const ALLOWED: crate::RuleId = crate::RuleId::from_index(445);
        pub const STACK: crate::RuleId = crate::RuleId::from_index(446);
    }
    pub mod tail {
        pub const ELSE: crate::RuleId = crate::RuleId::from_index(450);
        pub const FUNCTION_VALUES: crate::RuleId = crate::RuleId::from_index(453);
        pub const GUARANTEED: crate::RuleId = crate::RuleId::from_index(447);
        pub const HANDLERS: crate::RuleId = crate::RuleId::from_index(452);
        pub const MARKED: crate::RuleId = crate::RuleId::from_index(449);
        pub const PIPE: crate::RuleId = crate::RuleId::from_index(451);
        pub const POSITION: crate::RuleId = crate::RuleId::from_index(448);
    }
}
pub mod host {
    pub const TARGET: crate::RuleId = crate::RuleId::from_index(735);
    pub const WASM: crate::RuleId = crate::RuleId::from_index(745);
    pub mod args {
        pub const FAKE: crate::RuleId = crate::RuleId::from_index(950);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(947);
    }
    pub mod boundary {
        pub const FORMATS: crate::RuleId = crate::RuleId::from_index(761);
        pub const VALIDATION: crate::RuleId = crate::RuleId::from_index(760);
    }
    pub mod bytes {
        pub const FUNCTIONS: crate::RuleId = crate::RuleId::from_index(978);
        pub const INTEGERS: crate::RuleId = crate::RuleId::from_index(979);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(977);
    }
    pub mod cancel {
        pub const SIGNAL: crate::RuleId = crate::RuleId::from_index(762);
    }
    pub mod capability {
        pub const MODULE: crate::RuleId = crate::RuleId::from_index(737);
        pub const NAMES: crate::RuleId = crate::RuleId::from_index(736);
    }
    pub mod clock {
        pub const CAPABILITY: crate::RuleId = crate::RuleId::from_index(738);
        pub const EXACT_DURATION: crate::RuleId = crate::RuleId::from_index(743);
        pub const NOT_POSITIVE: crate::RuleId = crate::RuleId::from_index(744);
        pub const NOW: crate::RuleId = crate::RuleId::from_index(739);
        pub const STEADY: crate::RuleId = crate::RuleId::from_index(742);
        pub const WAIT: crate::RuleId = crate::RuleId::from_index(741);
        pub const ZONE: crate::RuleId = crate::RuleId::from_index(740);
    }
    pub mod console {
        pub const FAKE: crate::RuleId = crate::RuleId::from_index(946);
        pub const NO_FAIL: crate::RuleId = crate::RuleId::from_index(944);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(943);
        pub const READ_LINE: crate::RuleId = crate::RuleId::from_index(945);
    }
    pub mod defect {
        pub const REQUEST: crate::RuleId = crate::RuleId::from_index(757);
        pub const RESPONSE: crate::RuleId = crate::RuleId::from_index(758);
    }
    pub mod entry {
        pub const ARGS: crate::RuleId = crate::RuleId::from_index(752);
        pub const COUNT: crate::RuleId = crate::RuleId::from_index(750);
        pub const EXIT_CODE: crate::RuleId = crate::RuleId::from_index(748);
        pub const HANDLER_NAMES: crate::RuleId = crate::RuleId::from_index(751);
        pub const MAIN: crate::RuleId = crate::RuleId::from_index(746);
        pub const REAL_HANDLERS: crate::RuleId = crate::RuleId::from_index(747);
        pub const REQUESTS: crate::RuleId = crate::RuleId::from_index(756);
        pub const SCHEDULE: crate::RuleId = crate::RuleId::from_index(755);
        pub const SERVER: crate::RuleId = crate::RuleId::from_index(753);
        pub const SERVER_MAIN: crate::RuleId = crate::RuleId::from_index(754);
        pub const SIGNATURE: crate::RuleId = crate::RuleId::from_index(749);
    }
    pub mod env {
        pub const NO_SET: crate::RuleId = crate::RuleId::from_index(949);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(948);
    }
    pub mod fake {
        pub const HANDLERS: crate::RuleId = crate::RuleId::from_index(940);
    }
    pub mod fs {
        pub const DIRECTORIES: crate::RuleId = crate::RuleId::from_index(958);
        pub const FAKE: crate::RuleId = crate::RuleId::from_index(959);
        pub const HANDLES: crate::RuleId = crate::RuleId::from_index(956);
        pub const INFO: crate::RuleId = crate::RuleId::from_index(957);
        pub const LINES: crate::RuleId = crate::RuleId::from_index(954);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(951);
        pub const PATHS: crate::RuleId = crate::RuleId::from_index(952);
        pub const TEXT: crate::RuleId = crate::RuleId::from_index(953);
        pub const WRITE_HANDLES: crate::RuleId = crate::RuleId::from_index(955);
    }
    pub mod http {
        pub const CLIENT: crate::RuleId = crate::RuleId::from_index(965);
        pub const FAKE: crate::RuleId = crate::RuleId::from_index(969);
        pub const HEADERS: crate::RuleId = crate::RuleId::from_index(963);
        pub const MODULE: crate::RuleId = crate::RuleId::from_index(960);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(961);
        pub const REQUEST: crate::RuleId = crate::RuleId::from_index(964);
        pub const SERVE: crate::RuleId = crate::RuleId::from_index(967);
        pub const STATUS: crate::RuleId = crate::RuleId::from_index(962);
        pub const TIME_LIMIT: crate::RuleId = crate::RuleId::from_index(966);
        pub const URL: crate::RuleId = crate::RuleId::from_index(968);
    }
    pub mod module {
        pub const CONTENTS: crate::RuleId = crate::RuleId::from_index(938);
    }
    pub mod native {
        pub const HANDLERS: crate::RuleId = crate::RuleId::from_index(939);
    }
    pub mod net {
        pub const FAKE: crate::RuleId = crate::RuleId::from_index(976);
        pub const HANDLES: crate::RuleId = crate::RuleId::from_index(972);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(971);
        pub const PURPOSE: crate::RuleId = crate::RuleId::from_index(970);
        pub const RECEIVE: crate::RuleId = crate::RuleId::from_index(974);
        pub const SERVER: crate::RuleId = crate::RuleId::from_index(975);
        pub const TLS: crate::RuleId = crate::RuleId::from_index(973);
    }
    pub mod operation {
        pub const GENERIC: crate::RuleId = crate::RuleId::from_index(941);
    }
    pub mod random {
        pub const FAKE: crate::RuleId = crate::RuleId::from_index(983);
        pub const NATIVE: crate::RuleId = crate::RuleId::from_index(982);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(980);
        pub const RANGE: crate::RuleId = crate::RuleId::from_index(981);
    }
    pub mod reach {
        pub const CAPABILITY: crate::RuleId = crate::RuleId::from_index(733);
        pub const FOREIGN: crate::RuleId = crate::RuleId::from_index(734);
    }
    pub mod run {
        pub const STALLED: crate::RuleId = crate::RuleId::from_index(759);
    }
    pub mod test {
        pub const ANY_FAILURE: crate::RuleId = crate::RuleId::from_index(915);
        pub const CHECKS: crate::RuleId = crate::RuleId::from_index(912);
        pub const CHECK_PLACEMENT: crate::RuleId = crate::RuleId::from_index(922);
        pub const CHECK_REQUIRED: crate::RuleId = crate::RuleId::from_index(910);
        pub const CHECK_SUITE: crate::RuleId = crate::RuleId::from_index(924);
        pub const EXPECT_API: crate::RuleId = crate::RuleId::from_index(934);
        pub const EXPECT_FAILURE: crate::RuleId = crate::RuleId::from_index(933);
        pub const EXPECT_ORDERED: crate::RuleId = crate::RuleId::from_index(935);
        pub const FAILURE_SCOPE: crate::RuleId = crate::RuleId::from_index(914);
        pub const FAKES: crate::RuleId = crate::RuleId::from_index(917);
        pub const FAKES_REPLACE: crate::RuleId = crate::RuleId::from_index(916);
        pub const FAKE_CLOCK: crate::RuleId = crate::RuleId::from_index(919);
        pub const FAKE_CLOCK_FORM: crate::RuleId = crate::RuleId::from_index(920);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(906);
        pub const FORMS: crate::RuleId = crate::RuleId::from_index(908);
        pub const GENERATION: crate::RuleId = crate::RuleId::from_index(928);
        pub const INTEGRATION: crate::RuleId = crate::RuleId::from_index(907);
        pub const KINDS: crate::RuleId = crate::RuleId::from_index(905);
        pub const MACHINES: crate::RuleId = crate::RuleId::from_index(925);
        pub const NO_BOOL_CHECK: crate::RuleId = crate::RuleId::from_index(913);
        pub const NO_MATCH: crate::RuleId = crate::RuleId::from_index(911);
        pub const OUTCOMES: crate::RuleId = crate::RuleId::from_index(918);
        pub const PRINCIPLES: crate::RuleId = crate::RuleId::from_index(904);
        pub const PROPERTY: crate::RuleId = crate::RuleId::from_index(927);
        pub const PROPERTY_RUNS: crate::RuleId = crate::RuleId::from_index(929);
        pub const REAL_HANDLERS: crate::RuleId = crate::RuleId::from_index(909);
        pub const REPORT: crate::RuleId = crate::RuleId::from_index(932);
        pub const RUN: crate::RuleId = crate::RuleId::from_index(930);
        pub const RUN_OPTIONS: crate::RuleId = crate::RuleId::from_index(931);
        pub const SETTLE: crate::RuleId = crate::RuleId::from_index(926);
        pub const SUITE: crate::RuleId = crate::RuleId::from_index(921);
        pub const SUITE_PARAMETERS: crate::RuleId = crate::RuleId::from_index(923);
    }
    pub mod text {
        pub const INVALID_UTF8: crate::RuleId = crate::RuleId::from_index(942);
    }
}
pub mod intro {
    pub mod principles {
        pub const RANK: crate::RuleId = crate::RuleId::from_index(0);
    }
}
pub mod json {
    pub const CODEC: crate::RuleId = crate::RuleId::from_index(989);
    pub const ENCODE: crate::RuleId = crate::RuleId::from_index(987);
    pub const MODULE: crate::RuleId = crate::RuleId::from_index(984);
    pub const READ: crate::RuleId = crate::RuleId::from_index(988);
    pub const TREE: crate::RuleId = crate::RuleId::from_index(985);
    pub mod codec {
        pub const DECODE: crate::RuleId = crate::RuleId::from_index(991);
        pub const NO_RENAME: crate::RuleId = crate::RuleId::from_index(994);
        pub const OPAQUE: crate::RuleId = crate::RuleId::from_index(993);
        pub const SHAPE: crate::RuleId = crate::RuleId::from_index(990);
        pub const UNKNOWN_FIELDS: crate::RuleId = crate::RuleId::from_index(992);
    }
    pub mod parse {
        pub const FAILURE: crate::RuleId = crate::RuleId::from_index(986);
    }
}
pub mod lexical {
    pub mod bool {
        pub const LITERAL: crate::RuleId = crate::RuleId::from_index(23);
    }
    pub mod comma {
        pub const BREAKING: crate::RuleId = crate::RuleId::from_index(67);
        pub const MULTI_LINE: crate::RuleId = crate::RuleId::from_index(65);
        pub const ONE_LINE: crate::RuleId = crate::RuleId::from_index(66);
    }
    pub mod comment {
        pub const IN_STRING: crate::RuleId = crate::RuleId::from_index(15);
        pub const LINE: crate::RuleId = crate::RuleId::from_index(12);
        pub const NO_BLOCK: crate::RuleId = crate::RuleId::from_index(13);
        pub const NO_DOC: crate::RuleId = crate::RuleId::from_index(14);
    }
    pub mod end {
        pub const BLOCK_DECLARATION: crate::RuleId = crate::RuleId::from_index(61);
        pub const SEMICOLON: crate::RuleId = crate::RuleId::from_index(60);
        pub const SEMICOLON_DECLARATION: crate::RuleId = crate::RuleId::from_index(63);
        pub const SIGNATURE_LINES: crate::RuleId = crate::RuleId::from_index(64);
        pub const TEST_DECLARATION: crate::RuleId = crate::RuleId::from_index(62);
    }
    pub mod interpolation {
        pub const FORM: crate::RuleId = crate::RuleId::from_index(50);
        pub const NOT_PRINTABLE: crate::RuleId = crate::RuleId::from_index(52);
        pub const PRINTABLE: crate::RuleId = crate::RuleId::from_index(51);
        pub const SPACING: crate::RuleId = crate::RuleId::from_index(54);
        pub const TEXT: crate::RuleId = crate::RuleId::from_index(53);
    }
    pub mod multi_line {
        pub const BACKTICK: crate::RuleId = crate::RuleId::from_index(42);
        pub const BLANK_LINES: crate::RuleId = crate::RuleId::from_index(47);
        pub const EDGES: crate::RuleId = crate::RuleId::from_index(46);
        pub const ESCAPES: crate::RuleId = crate::RuleId::from_index(48);
        pub const INDENT: crate::RuleId = crate::RuleId::from_index(44);
        pub const INTERPOLATION: crate::RuleId = crate::RuleId::from_index(45);
        pub const MIXED_INDENT: crate::RuleId = crate::RuleId::from_index(49);
        pub const SPAN: crate::RuleId = crate::RuleId::from_index(43);
    }
    pub mod name {
        pub const ACRONYM: crate::RuleId = crate::RuleId::from_index(20);
        pub const DIGITS: crate::RuleId = crate::RuleId::from_index(18);
        pub const FORMS: crate::RuleId = crate::RuleId::from_index(16);
        pub const KEYWORD: crate::RuleId = crate::RuleId::from_index(17);
        pub const LETTERS: crate::RuleId = crate::RuleId::from_index(19);
        pub const SINGLE_LETTER: crate::RuleId = crate::RuleId::from_index(21);
        pub const WILDCARD: crate::RuleId = crate::RuleId::from_index(22);
    }
    pub mod number {
        pub const BASES: crate::RuleId = crate::RuleId::from_index(31);
        pub const EXPONENT: crate::RuleId = crate::RuleId::from_index(32);
        pub const FRACTION_FORM: crate::RuleId = crate::RuleId::from_index(28);
        pub const FRACTION_GROUPING: crate::RuleId = crate::RuleId::from_index(29);
        pub const GROUPING: crate::RuleId = crate::RuleId::from_index(26);
        pub const LEADING_ZERO: crate::RuleId = crate::RuleId::from_index(30);
        pub const NEGATIVE: crate::RuleId = crate::RuleId::from_index(33);
        pub const NO_SPACE: crate::RuleId = crate::RuleId::from_index(27);
        pub const RANGE: crate::RuleId = crate::RuleId::from_index(34);
        pub const SUFFIX: crate::RuleId = crate::RuleId::from_index(25);
    }
    pub mod source {
        pub const ENCODING: crate::RuleId = crate::RuleId::from_index(6);
        pub const LINE_END: crate::RuleId = crate::RuleId::from_index(7);
    }
    pub mod space {
        pub const INDENTATION: crate::RuleId = crate::RuleId::from_index(10);
        pub const LINE_BREAK: crate::RuleId = crate::RuleId::from_index(9);
        pub const SEPARATOR: crate::RuleId = crate::RuleId::from_index(8);
        pub const TAB: crate::RuleId = crate::RuleId::from_index(11);
    }
    pub mod string {
        pub const BRACE: crate::RuleId = crate::RuleId::from_index(39);
        pub const CLOSE_BRACE: crate::RuleId = crate::RuleId::from_index(40);
        pub const ESCAPES: crate::RuleId = crate::RuleId::from_index(37);
        pub const ESCAPE_CLOSED: crate::RuleId = crate::RuleId::from_index(38);
        pub const ONE_LINE: crate::RuleId = crate::RuleId::from_index(36);
        pub const QUOTES: crate::RuleId = crate::RuleId::from_index(35);
        pub const UNICODE_ESCAPE: crate::RuleId = crate::RuleId::from_index(41);
    }
    pub mod time {
        pub const AT_DIGIT: crate::RuleId = crate::RuleId::from_index(74);
        pub const CHECKED: crate::RuleId = crate::RuleId::from_index(69);
        pub const EXTENDED_YEAR: crate::RuleId = crate::RuleId::from_index(72);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(68);
        pub const FORMS_ONLY: crate::RuleId = crate::RuleId::from_index(73);
        pub const FRACTION: crate::RuleId = crate::RuleId::from_index(71);
        pub const NO_ZONED: crate::RuleId = crate::RuleId::from_index(70);
    }
    pub mod token {
        pub const ANGLE: crate::RuleId = crate::RuleId::from_index(59);
        pub const HASH: crate::RuleId = crate::RuleId::from_index(58);
        pub const LIST: crate::RuleId = crate::RuleId::from_index(55);
        pub const LONGEST: crate::RuleId = crate::RuleId::from_index(57);
        pub const WORDS: crate::RuleId = crate::RuleId::from_index(56);
    }
    pub mod unit {
        pub const LITERAL: crate::RuleId = crate::RuleId::from_index(24);
    }
}
pub mod library {
    pub mod standard {
        pub const CONVENTIONS: crate::RuleId = crate::RuleId::from_index(937);
        pub const MODULES: crate::RuleId = crate::RuleId::from_index(936);
    }
}
pub mod machines {
    pub const BACKGROUND: crate::RuleId = crate::RuleId::from_index(673);
    pub const DONE: crate::RuleId = crate::RuleId::from_index(663);
    pub const SEND: crate::RuleId = crate::RuleId::from_index(656);
    pub const START: crate::RuleId = crate::RuleId::from_index(655);
    pub const WAIT_EVENT: crate::RuleId = crate::RuleId::from_index(657);
    pub mod address {
        pub const EQUALITY: crate::RuleId = crate::RuleId::from_index(669);
        pub const VALUE: crate::RuleId = crate::RuleId::from_index(668);
    }
    pub mod after {
        pub const CLOCK: crate::RuleId = crate::RuleId::from_index(638);
        pub const DURATION: crate::RuleId = crate::RuleId::from_index(637);
        pub const FIXED_TIME: crate::RuleId = crate::RuleId::from_index(641);
        pub const NOT_POSITIVE: crate::RuleId = crate::RuleId::from_index(643);
        pub const SAME_MOMENT: crate::RuleId = crate::RuleId::from_index(642);
        pub const SEVERAL: crate::RuleId = crate::RuleId::from_index(640);
        pub const START: crate::RuleId = crate::RuleId::from_index(636);
        pub const STEADY: crate::RuleId = crate::RuleId::from_index(639);
    }
    pub mod capability {
        pub const FAKE: crate::RuleId = crate::RuleId::from_index(652);
        pub const FAKE_FORM: crate::RuleId = crate::RuleId::from_index(653);
        pub const NAME: crate::RuleId = crate::RuleId::from_index(646);
        pub const NEEDS: crate::RuleId = crate::RuleId::from_index(647);
        pub const OTHER_REGION: crate::RuleId = crate::RuleId::from_index(654);
        pub const REGION_END: crate::RuleId = crate::RuleId::from_index(651);
        pub const RUN: crate::RuleId = crate::RuleId::from_index(648);
        pub const RUN_FORMS: crate::RuleId = crate::RuleId::from_index(649);
        pub const RUN_NEEDS: crate::RuleId = crate::RuleId::from_index(650);
    }
    pub mod context {
        pub const NOT_IN_INITIAL: crate::RuleId = crate::RuleId::from_index(589);
        pub const READ: crate::RuleId = crate::RuleId::from_index(588);
    }
    pub mod decl {
        pub const CONTEXT_TYPE: crate::RuleId = crate::RuleId::from_index(575);
        pub const EVENT_TYPE: crate::RuleId = crate::RuleId::from_index(577);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(574);
        pub const GENERIC: crate::RuleId = crate::RuleId::from_index(578);
        pub const NEEDS: crate::RuleId = crate::RuleId::from_index(579);
        pub const NEEDS_EXACT: crate::RuleId = crate::RuleId::from_index(580);
        pub const NO_FAILS: crate::RuleId = crate::RuleId::from_index(581);
        pub const REJECTION_TYPE: crate::RuleId = crate::RuleId::from_index(576);
    }
    pub mod done {
        pub const ALREADY_ENDED: crate::RuleId = crate::RuleId::from_index(667);
        pub const FINAL_REQUIRED: crate::RuleId = crate::RuleId::from_index(664);
        pub const NO_FAIL: crate::RuleId = crate::RuleId::from_index(665);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(666);
    }
    pub mod end {
        pub const WHEN: crate::RuleId = crate::RuleId::from_index(672);
    }
    pub mod initial {
        pub const CONTEXT_REQUIRED: crate::RuleId = crate::RuleId::from_index(586);
        pub const OMITTED: crate::RuleId = crate::RuleId::from_index(584);
        pub const PURE: crate::RuleId = crate::RuleId::from_index(583);
        pub const REQUIRED: crate::RuleId = crate::RuleId::from_index(585);
        pub const RETURNS: crate::RuleId = crate::RuleId::from_index(582);
        pub const UNIT: crate::RuleId = crate::RuleId::from_index(587);
    }
    pub mod leave {
        pub const CANCEL: crate::RuleId = crate::RuleId::from_index(644);
        pub const REENTER: crate::RuleId = crate::RuleId::from_index(645);
    }
    pub mod on {
        pub const COVER: crate::RuleId = crate::RuleId::from_index(602);
        pub const EXPLICIT: crate::RuleId = crate::RuleId::from_index(603);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(599);
        pub const NO_SHADOW: crate::RuleId = crate::RuleId::from_index(604);
        pub const ONE_AT_A_TIME: crate::RuleId = crate::RuleId::from_index(606);
        pub const ORDER: crate::RuleId = crate::RuleId::from_index(601);
        pub const UNREACHABLE: crate::RuleId = crate::RuleId::from_index(605);
        pub const WHEN: crate::RuleId = crate::RuleId::from_index(600);
    }
    pub mod ops {
        pub const ENDED: crate::RuleId = crate::RuleId::from_index(661);
        pub const FINAL_QUEUED: crate::RuleId = crate::RuleId::from_index(662);
    }
    pub mod outcome {
        pub const MATCH: crate::RuleId = crate::RuleId::from_index(612);
        pub const STAY_AFTER_RESULT: crate::RuleId = crate::RuleId::from_index(615);
    }
    pub mod reject {
        pub const EVENTS_ONLY: crate::RuleId = crate::RuleId::from_index(622);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(618);
        pub const NO_SET: crate::RuleId = crate::RuleId::from_index(619);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(620);
        pub const WHO_SEES: crate::RuleId = crate::RuleId::from_index(621);
    }
    pub mod set {
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(617);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(616);
    }
    pub mod snapshot {
        pub const CALL: crate::RuleId = crate::RuleId::from_index(660);
        pub const COPY: crate::RuleId = crate::RuleId::from_index(671);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(670);
    }
    pub mod state {
        pub const BLOCK: crate::RuleId = crate::RuleId::from_index(590);
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(593);
        pub const FINAL: crate::RuleId = crate::RuleId::from_index(594);
        pub const FINAL_OPTIONAL: crate::RuleId = crate::RuleId::from_index(595);
        pub const ITEM_ORDER: crate::RuleId = crate::RuleId::from_index(598);
        pub const START: crate::RuleId = crate::RuleId::from_index(591);
        pub const START_ONE: crate::RuleId = crate::RuleId::from_index(592);
        pub const UNIQUE: crate::RuleId = crate::RuleId::from_index(596);
        pub const UNREACHABLE: crate::RuleId = crate::RuleId::from_index(597);
    }
    pub mod stay {
        pub const KEEPS: crate::RuleId = crate::RuleId::from_index(613);
        pub const TIMERS: crate::RuleId = crate::RuleId::from_index(614);
    }
    pub mod target {
        pub const ENTER: crate::RuleId = crate::RuleId::from_index(607);
        pub const EXPRESSION: crate::RuleId = crate::RuleId::from_index(610);
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(608);
        pub const REENTER: crate::RuleId = crate::RuleId::from_index(609);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(611);
    }
    pub mod transition {
        pub const NO_FAIL: crate::RuleId = crate::RuleId::from_index(624);
        pub const PURE: crate::RuleId = crate::RuleId::from_index(623);
    }
    pub mod wait_event {
        pub const NEVER: crate::RuleId = crate::RuleId::from_index(659);
        pub const REJECTION: crate::RuleId = crate::RuleId::from_index(658);
    }
    pub mod work {
        pub const ARMS: crate::RuleId = crate::RuleId::from_index(628);
        pub const CANT_FAIL: crate::RuleId = crate::RuleId::from_index(633);
        pub const CAPABILITY: crate::RuleId = crate::RuleId::from_index(626);
        pub const CATCH: crate::RuleId = crate::RuleId::from_index(627);
        pub const CATCH_KINDS: crate::RuleId = crate::RuleId::from_index(631);
        pub const COUNT: crate::RuleId = crate::RuleId::from_index(632);
        pub const HANDLERS: crate::RuleId = crate::RuleId::from_index(630);
        pub const MACHINES: crate::RuleId = crate::RuleId::from_index(634);
        pub const ONLY_EFFECTS: crate::RuleId = crate::RuleId::from_index(629);
        pub const ORDERING: crate::RuleId = crate::RuleId::from_index(635);
        pub const START: crate::RuleId = crate::RuleId::from_index(625);
    }
}
pub mod matching {
    pub mod arm {
        pub const ORDER: crate::RuleId = crate::RuleId::from_index(375);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(374);
        pub const UNREACHABLE: crate::RuleId = crate::RuleId::from_index(376);
        pub const VALUE: crate::RuleId = crate::RuleId::from_index(373);
    }
    pub mod array {
        pub const FORMS: crate::RuleId = crate::RuleId::from_index(391);
        pub const REST_POSITION: crate::RuleId = crate::RuleId::from_index(392);
    }
    pub mod r#as {
        pub const BINDS: crate::RuleId = crate::RuleId::from_index(395);
        pub const PRECEDENCE: crate::RuleId = crate::RuleId::from_index(398);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(396);
    }
    pub mod brand {
        pub const PATTERN: crate::RuleId = crate::RuleId::from_index(390);
    }
    pub mod coverage {
        pub const ARRAYS: crate::RuleId = crate::RuleId::from_index(420);
        pub const BY_VALUES: crate::RuleId = crate::RuleId::from_index(409);
        pub const COMPLETE: crate::RuleId = crate::RuleId::from_index(408);
        pub const DECIMAL: crate::RuleId = crate::RuleId::from_index(419);
        pub const FINAL_STATES: crate::RuleId = crate::RuleId::from_index(423);
        pub const IGNORED_FIELDS: crate::RuleId = crate::RuleId::from_index(414);
        pub const INT: crate::RuleId = crate::RuleId::from_index(417);
        pub const INT_BOUNDS: crate::RuleId = crate::RuleId::from_index(418);
        pub const LISTED_VARIANTS: crate::RuleId = crate::RuleId::from_index(411);
        pub const NO_WILDCARD_VARIANTS: crate::RuleId = crate::RuleId::from_index(410);
        pub const POSITION: crate::RuleId = crate::RuleId::from_index(413);
        pub const SOLE_NAME: crate::RuleId = crate::RuleId::from_index(412);
        pub const TYPE_PATTERN: crate::RuleId = crate::RuleId::from_index(422);
        pub const UNIONS: crate::RuleId = crate::RuleId::from_index(421);
        pub const WILDCARD_NUMBERS: crate::RuleId = crate::RuleId::from_index(415);
        pub const WILDCARD_OTHER: crate::RuleId = crate::RuleId::from_index(416);
    }
    pub mod guard {
        pub const BOOL: crate::RuleId = crate::RuleId::from_index(405);
        pub const EFFECTS: crate::RuleId = crate::RuleId::from_index(407);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(404);
        pub const NO_COVERAGE: crate::RuleId = crate::RuleId::from_index(406);
    }
    pub mod r#let {
        pub const DEFINITION: crate::RuleId = crate::RuleId::from_index(427);
    }
    pub mod literal {
        pub const FLOAT: crate::RuleId = crate::RuleId::from_index(380);
        pub const MATCH: crate::RuleId = crate::RuleId::from_index(379);
    }
    pub mod r#match {
        pub const CONDITION: crate::RuleId = crate::RuleId::from_index(371);
        pub const EXPRESSION: crate::RuleId = crate::RuleId::from_index(369);
        pub const ONLY_BRANCHING: crate::RuleId = crate::RuleId::from_index(370);
        pub const SCRUTINEE_LITERAL: crate::RuleId = crate::RuleId::from_index(372);
    }
    pub mod or {
        pub const ALTERNATIVES: crate::RuleId = crate::RuleId::from_index(393);
        pub const SAME_NAMES: crate::RuleId = crate::RuleId::from_index(394);
    }
    pub mod pattern {
        pub const KINDS: crate::RuleId = crate::RuleId::from_index(377);
        pub const NAME: crate::RuleId = crate::RuleId::from_index(378);
    }
    pub mod range {
        pub const EMPTY: crate::RuleId = crate::RuleId::from_index(383);
        pub const FORMS: crate::RuleId = crate::RuleId::from_index(381);
        pub const TYPES: crate::RuleId = crate::RuleId::from_index(382);
    }
    pub mod record {
        pub const ALL_FIELDS: crate::RuleId = crate::RuleId::from_index(387);
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(386);
        pub const FIELD_ORDER: crate::RuleId = crate::RuleId::from_index(389);
        pub const SHORTHAND: crate::RuleId = crate::RuleId::from_index(388);
    }
    pub mod several {
        pub const COUNT: crate::RuleId = crate::RuleId::from_index(425);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(424);
        pub const OR_ROWS: crate::RuleId = crate::RuleId::from_index(426);
    }
    pub mod template {
        pub const ALONE: crate::RuleId = crate::RuleId::from_index(403);
        pub const BINDS: crate::RuleId = crate::RuleId::from_index(399);
        pub const EMPTY: crate::RuleId = crate::RuleId::from_index(402);
        pub const SEPARATED: crate::RuleId = crate::RuleId::from_index(400);
        pub const SHORTEST: crate::RuleId = crate::RuleId::from_index(401);
    }
    pub mod r#type {
        pub const PATTERN: crate::RuleId = crate::RuleId::from_index(397);
    }
    pub mod variant {
        pub const BRACES: crate::RuleId = crate::RuleId::from_index(385);
        pub const NO_FIELDS: crate::RuleId = crate::RuleId::from_index(384);
    }
}
pub mod memory {
    pub mod alloc {
        pub const MODEL: crate::RuleId = crate::RuleId::from_index(711);
        pub const NONE: crate::RuleId = crate::RuleId::from_index(710);
    }
    pub mod copy {
        pub const COST: crate::RuleId = crate::RuleId::from_index(719);
        pub const INVISIBLE: crate::RuleId = crate::RuleId::from_index(718);
    }
    pub mod defect {
        pub const DEFINITION: crate::RuleId = crate::RuleId::from_index(726);
        pub const EXPLICIT: crate::RuleId = crate::RuleId::from_index(732);
        pub const MEMORY: crate::RuleId = crate::RuleId::from_index(729);
        pub const OVERFLOW: crate::RuleId = crate::RuleId::from_index(728);
        pub const PROVEN: crate::RuleId = crate::RuleId::from_index(730);
        pub const REPORT: crate::RuleId = crate::RuleId::from_index(731);
        pub const UNHANDLED: crate::RuleId = crate::RuleId::from_index(727);
    }
    pub mod eval {
        pub const STATEMENTS: crate::RuleId = crate::RuleId::from_index(725);
    }
    pub mod machine {
        pub const COPY: crate::RuleId = crate::RuleId::from_index(722);
        pub const COUNT: crate::RuleId = crate::RuleId::from_index(723);
        pub const FREE: crate::RuleId = crate::RuleId::from_index(724);
        pub const REGION: crate::RuleId = crate::RuleId::from_index(720);
        pub const TRANSITION: crate::RuleId = crate::RuleId::from_index(721);
    }
    pub mod reuse {
        pub const IN_PLACE: crate::RuleId = crate::RuleId::from_index(717);
    }
    pub mod scope {
        pub const CAPTURED: crate::RuleId = crate::RuleId::from_index(716);
        pub const EXTENT: crate::RuleId = crate::RuleId::from_index(715);
        pub const FREE: crate::RuleId = crate::RuleId::from_index(712);
        pub const LIFETIME: crate::RuleId = crate::RuleId::from_index(714);
        pub const RETURN: crate::RuleId = crate::RuleId::from_index(713);
    }
    pub mod value {
        pub const MUTABLE: crate::RuleId = crate::RuleId::from_index(709);
        pub const SEMANTICS: crate::RuleId = crate::RuleId::from_index(708);
    }
}
pub mod modules {
    pub mod build {
        pub const APART: crate::RuleId = crate::RuleId::from_index(127);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(122);
        pub const IMPORTS: crate::RuleId = crate::RuleId::from_index(126);
        pub const LITERAL: crate::RuleId = crate::RuleId::from_index(123);
        pub const NO_RUN: crate::RuleId = crate::RuleId::from_index(124);
        pub const OTHER: crate::RuleId = crate::RuleId::from_index(125);
    }
    pub mod cycle {
        pub const NONE: crate::RuleId = crate::RuleId::from_index(108);
    }
    pub mod export {
        pub const CHILDREN: crate::RuleId = crate::RuleId::from_index(116);
        pub const NO_NAMES: crate::RuleId = crate::RuleId::from_index(118);
        pub const PATH: crate::RuleId = crate::RuleId::from_index(117);
    }
    pub mod file {
        pub const BUILD: crate::RuleId = crate::RuleId::from_index(81);
        pub const NAME: crate::RuleId = crate::RuleId::from_index(79);
        pub const NOT_IN_PATH: crate::RuleId = crate::RuleId::from_index(80);
    }
    pub mod import {
        pub const BY_NAME: crate::RuleId = crate::RuleId::from_index(87);
        pub const COLLISION_KIND: crate::RuleId = crate::RuleId::from_index(92);
        pub const COLLISION_WHICH: crate::RuleId = crate::RuleId::from_index(93);
        pub const FREE: crate::RuleId = crate::RuleId::from_index(90);
        pub const MEMBER: crate::RuleId = crate::RuleId::from_index(91);
        pub const ONE_MODULE: crate::RuleId = crate::RuleId::from_index(86);
        pub const RENAME: crate::RuleId = crate::RuleId::from_index(88);
        pub const REPEAT: crate::RuleId = crate::RuleId::from_index(94);
        pub const TOP: crate::RuleId = crate::RuleId::from_index(85);
        pub const TYPE_NAMESPACE: crate::RuleId = crate::RuleId::from_index(89);
        pub const UNUSED: crate::RuleId = crate::RuleId::from_index(95);
    }
    pub mod layer {
        pub const DOWNWARD: crate::RuleId = crate::RuleId::from_index(147);
        pub const OF_MODULE: crate::RuleId = crate::RuleId::from_index(143);
        pub const ORDER: crate::RuleId = crate::RuleId::from_index(142);
        pub const PACKAGES: crate::RuleId = crate::RuleId::from_index(150);
    }
    pub mod r#mod {
        pub const FILE: crate::RuleId = crate::RuleId::from_index(121);
        pub const MISSING: crate::RuleId = crate::RuleId::from_index(140);
        pub const TOP_LEVEL: crate::RuleId = crate::RuleId::from_index(141);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(139);
    }
    pub mod module {
        pub const EMPTY_FOLDER: crate::RuleId = crate::RuleId::from_index(82);
        pub const FOLDER: crate::RuleId = crate::RuleId::from_index(75);
        pub const GAP: crate::RuleId = crate::RuleId::from_index(83);
        pub const ORDER: crate::RuleId = crate::RuleId::from_index(77);
        pub const ROOT: crate::RuleId = crate::RuleId::from_index(84);
        pub const SHARED: crate::RuleId = crate::RuleId::from_index(76);
        pub const UNIQUE: crate::RuleId = crate::RuleId::from_index(78);
    }
    pub mod path {
        pub const FOLDER_CASE: crate::RuleId = crate::RuleId::from_index(104);
        pub const PACKAGE: crate::RuleId = crate::RuleId::from_index(99);
        pub const PACKAGE_ROOT: crate::RuleId = crate::RuleId::from_index(106);
        pub const PLAIN: crate::RuleId = crate::RuleId::from_index(97);
        pub const PROJECT: crate::RuleId = crate::RuleId::from_index(98);
        pub const PROJECT_FILE: crate::RuleId = crate::RuleId::from_index(100);
        pub const PROJECT_RESERVED: crate::RuleId = crate::RuleId::from_index(101);
        pub const RELATIVE: crate::RuleId = crate::RuleId::from_index(107);
        pub const STANDARD: crate::RuleId = crate::RuleId::from_index(102);
        pub const STRING: crate::RuleId = crate::RuleId::from_index(96);
        pub const TERO_RESERVED: crate::RuleId = crate::RuleId::from_index(103);
        pub const UNKNOWN: crate::RuleId = crate::RuleId::from_index(105);
    }
    pub mod program {
        pub const DROP_UNUSED: crate::RuleId = crate::RuleId::from_index(153);
        pub const SPECIALISE: crate::RuleId = crate::RuleId::from_index(152);
        pub const WHOLE: crate::RuleId = crate::RuleId::from_index(151);
    }
    pub mod project {
        pub const EXACT: crate::RuleId = crate::RuleId::from_index(133);
        pub const FILE: crate::RuleId = crate::RuleId::from_index(119);
        pub const IMPORT: crate::RuleId = crate::RuleId::from_index(131);
        pub const LAYER_TYPE: crate::RuleId = crate::RuleId::from_index(129);
        pub const LAYER_VARIANTS: crate::RuleId = crate::RuleId::from_index(130);
        pub const NAME_USE: crate::RuleId = crate::RuleId::from_index(137);
        pub const PACKAGES: crate::RuleId = crate::RuleId::from_index(132);
        pub const PACKAGE_UNIQUE: crate::RuleId = crate::RuleId::from_index(134);
        pub const ROOT: crate::RuleId = crate::RuleId::from_index(120);
        pub const SOURCE: crate::RuleId = crate::RuleId::from_index(136);
        pub const TRANSITIVE: crate::RuleId = crate::RuleId::from_index(138);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(128);
        pub const VERSION_FORM: crate::RuleId = crate::RuleId::from_index(135);
    }
    pub mod uses {
        pub const CHECK: crate::RuleId = crate::RuleId::from_index(145);
        pub const COVERS: crate::RuleId = crate::RuleId::from_index(148);
        pub const IMPORT: crate::RuleId = crate::RuleId::from_index(146);
        pub const LIST: crate::RuleId = crate::RuleId::from_index(144);
        pub const OWN: crate::RuleId = crate::RuleId::from_index(149);
    }
    pub mod visible {
        pub const ANCESTOR: crate::RuleId = crate::RuleId::from_index(113);
        pub const CHAIN: crate::RuleId = crate::RuleId::from_index(112);
        pub const DECLARATIONS: crate::RuleId = crate::RuleId::from_index(115);
        pub const EXPORT: crate::RuleId = crate::RuleId::from_index(111);
        pub const INTERNAL: crate::RuleId = crate::RuleId::from_index(109);
        pub const NEAR: crate::RuleId = crate::RuleId::from_index(110);
        pub const PACKAGE: crate::RuleId = crate::RuleId::from_index(114);
    }
}
pub mod names {
    pub mod case {
        pub const ENFORCED: crate::RuleId = crate::RuleId::from_index(157);
        pub const LAYER: crate::RuleId = crate::RuleId::from_index(161);
        pub const PACKAGE: crate::RuleId = crate::RuleId::from_index(162);
        pub const PASCAL: crate::RuleId = crate::RuleId::from_index(155);
        pub const PRODUCTIONS: crate::RuleId = crate::RuleId::from_index(156);
        pub const PROJECT: crate::RuleId = crate::RuleId::from_index(160);
        pub const SNAKE: crate::RuleId = crate::RuleId::from_index(154);
        pub const STATE: crate::RuleId = crate::RuleId::from_index(158);
        pub const TYPE_PARAMETER: crate::RuleId = crate::RuleId::from_index(159);
    }
    pub mod keyword {
        pub const AFTER_DOT: crate::RuleId = crate::RuleId::from_index(193);
        pub const BUILD_FILES: crate::RuleId = crate::RuleId::from_index(199);
        pub const CONTEXTUAL: crate::RuleId = crate::RuleId::from_index(194);
        pub const CONTEXTUAL_FIELD: crate::RuleId = crate::RuleId::from_index(197);
        pub const CONTEXTUAL_INSIDE: crate::RuleId = crate::RuleId::from_index(196);
        pub const CONTEXTUAL_OUTSIDE: crate::RuleId = crate::RuleId::from_index(195);
        pub const ELSE_FOR: crate::RuleId = crate::RuleId::from_index(191);
        pub const LIST: crate::RuleId = crate::RuleId::from_index(190);
        pub const RESERVED: crate::RuleId = crate::RuleId::from_index(192);
        pub const TEST_FILES: crate::RuleId = crate::RuleId::from_index(198);
    }
    pub mod scope {
        pub const ARM: crate::RuleId = crate::RuleId::from_index(175);
        pub const BLOCK: crate::RuleId = crate::RuleId::from_index(174);
        pub const FUNCTION_VALUE: crate::RuleId = crate::RuleId::from_index(176);
        pub const HANDLER_PARAMETER: crate::RuleId = crate::RuleId::from_index(178);
        pub const HANDLER_SETUP: crate::RuleId = crate::RuleId::from_index(177);
        pub const IMPORT_FILE: crate::RuleId = crate::RuleId::from_index(171);
        pub const LET: crate::RuleId = crate::RuleId::from_index(173);
        pub const MACHINE_CONTEXT: crate::RuleId = crate::RuleId::from_index(180);
        pub const MACHINE_PARAMETER: crate::RuleId = crate::RuleId::from_index(179);
        pub const MODULE: crate::RuleId = crate::RuleId::from_index(168);
        pub const MODULE_ORDER: crate::RuleId = crate::RuleId::from_index(169);
        pub const PARAMETER: crate::RuleId = crate::RuleId::from_index(172);
        pub const STATE_FIELD: crate::RuleId = crate::RuleId::from_index(181);
        pub const STATE_NAME: crate::RuleId = crate::RuleId::from_index(182);
        pub const UNKNOWN: crate::RuleId = crate::RuleId::from_index(170);
    }
    pub mod shadow {
        pub const ARMS: crate::RuleId = crate::RuleId::from_index(186);
        pub const FUNCTION_VALUE: crate::RuleId = crate::RuleId::from_index(184);
        pub const NONE: crate::RuleId = crate::RuleId::from_index(183);
        pub const TOP_LEVEL: crate::RuleId = crate::RuleId::from_index(185);
    }
    pub mod space {
        pub const BY_CASE: crate::RuleId = crate::RuleId::from_index(163);
        pub const MEMBERS: crate::RuleId = crate::RuleId::from_index(166);
        pub const MEMBER_UNIQUE: crate::RuleId = crate::RuleId::from_index(167);
        pub const PASCAL_TOP: crate::RuleId = crate::RuleId::from_index(164);
        pub const SNAKE_TOP: crate::RuleId = crate::RuleId::from_index(165);
    }
    pub mod unused {
        pub const BINDING: crate::RuleId = crate::RuleId::from_index(187);
        pub const PARAMETER: crate::RuleId = crate::RuleId::from_index(188);
        pub const TOP_LEVEL: crate::RuleId = crate::RuleId::from_index(189);
    }
}
pub mod notation {
    pub const EXAMPLES: crate::RuleId = crate::RuleId::from_index(5);
    pub const GRAMMAR: crate::RuleId = crate::RuleId::from_index(4);
    pub const STATUS: crate::RuleId = crate::RuleId::from_index(3);
    pub const WORDING: crate::RuleId = crate::RuleId::from_index(2);
    pub mod rule {
        pub const ID: crate::RuleId = crate::RuleId::from_index(1);
    }
}
pub mod prelude {
    pub const CONTENTS: crate::RuleId = crate::RuleId::from_index(763);
    pub const EXIT_CODE: crate::RuleId = crate::RuleId::from_index(897);
    pub const NAME_CLASH: crate::RuleId = crate::RuleId::from_index(765);
    pub const NO_IMPORT: crate::RuleId = crate::RuleId::from_index(764);
    pub mod array {
        pub const CLAMP: crate::RuleId = crate::RuleId::from_index(826);
        pub const EACH: crate::RuleId = crate::RuleId::from_index(830);
        pub const EMPTY: crate::RuleId = crate::RuleId::from_index(820);
        pub const EQUALITY: crate::RuleId = crate::RuleId::from_index(831);
        pub const EXTREMES: crate::RuleId = crate::RuleId::from_index(836);
        pub const FUNCTIONS: crate::RuleId = crate::RuleId::from_index(824);
        pub const GET_SIGNATURE: crate::RuleId = crate::RuleId::from_index(819);
        pub const GROUPS: crate::RuleId = crate::RuleId::from_index(832);
        pub const INDEX: crate::RuleId = crate::RuleId::from_index(825);
        pub const KEYS: crate::RuleId = crate::RuleId::from_index(833);
        pub const MAP: crate::RuleId = crate::RuleId::from_index(821);
        pub const RANGE: crate::RuleId = crate::RuleId::from_index(827);
        pub const REDUCE: crate::RuleId = crate::RuleId::from_index(822);
        pub const REDUCE_ORDER: crate::RuleId = crate::RuleId::from_index(829);
        pub const SIGNATURES: crate::RuleId = crate::RuleId::from_index(823);
        pub const SORT: crate::RuleId = crate::RuleId::from_index(834);
        pub const SORT_BY: crate::RuleId = crate::RuleId::from_index(835);
        pub const UNFOLD: crate::RuleId = crate::RuleId::from_index(828);
    }
    pub mod bool {
        pub const PARSE: crate::RuleId = crate::RuleId::from_index(776);
    }
    pub mod build {
        pub const MODULE: crate::RuleId = crate::RuleId::from_index(902);
        pub const TYPES: crate::RuleId = crate::RuleId::from_index(903);
    }
    pub mod date {
        pub const ADD: crate::RuleId = crate::RuleId::from_index(871);
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(874);
        pub const MORE: crate::RuleId = crate::RuleId::from_index(876);
        pub const MORE_FIELDS: crate::RuleId = crate::RuleId::from_index(875);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(870);
        pub const TO_ZONED: crate::RuleId = crate::RuleId::from_index(873);
        pub const UNTIL: crate::RuleId = crate::RuleId::from_index(872);
    }
    pub mod date_time {
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(880);
        pub const MORE: crate::RuleId = crate::RuleId::from_index(881);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(879);
    }
    pub mod decimal {
        pub const COMPARE: crate::RuleId = crate::RuleId::from_index(795);
        pub const CONVERT: crate::RuleId = crate::RuleId::from_index(796);
        pub const EMPTY: crate::RuleId = crate::RuleId::from_index(799);
        pub const POWER: crate::RuleId = crate::RuleId::from_index(798);
        pub const ROUND: crate::RuleId = crate::RuleId::from_index(794);
        pub const SCALE: crate::RuleId = crate::RuleId::from_index(797);
        pub const TEXT: crate::RuleId = crate::RuleId::from_index(793);
    }
    pub mod duration {
        pub const ADD: crate::RuleId = crate::RuleId::from_index(867);
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(868);
        pub const MORE: crate::RuleId = crate::RuleId::from_index(869);
        pub const UNITS: crate::RuleId = crate::RuleId::from_index(866);
    }
    pub mod exit_code {
        pub const FUNCTIONS: crate::RuleId = crate::RuleId::from_index(898);
    }
    pub mod float {
        pub const AGGREGATE: crate::RuleId = crate::RuleId::from_index(792);
        pub const COMPARE: crate::RuleId = crate::RuleId::from_index(790);
        pub const CONVERT: crate::RuleId = crate::RuleId::from_index(791);
        pub const IEEE: crate::RuleId = crate::RuleId::from_index(786);
        pub const ROUND: crate::RuleId = crate::RuleId::from_index(789);
        pub const TEXT: crate::RuleId = crate::RuleId::from_index(787);
        pub const TO_FIXED: crate::RuleId = crate::RuleId::from_index(788);
    }
    pub mod instant {
        pub const ADD: crate::RuleId = crate::RuleId::from_index(890);
        pub const MORE: crate::RuleId = crate::RuleId::from_index(892);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(889);
        pub const UNTIL: crate::RuleId = crate::RuleId::from_index(891);
    }
    pub mod int {
        pub const BITS: crate::RuleId = crate::RuleId::from_index(782);
        pub const CHECKED: crate::RuleId = crate::RuleId::from_index(783);
        pub const DEFECTS: crate::RuleId = crate::RuleId::from_index(781);
        pub const DIVISION: crate::RuleId = crate::RuleId::from_index(780);
        pub const EMPTY: crate::RuleId = crate::RuleId::from_index(785);
        pub const GCD: crate::RuleId = crate::RuleId::from_index(784);
        pub const PARSE: crate::RuleId = crate::RuleId::from_index(778);
        pub const RADIX: crate::RuleId = crate::RuleId::from_index(779);
        pub const REMAINDER_DIVISOR: crate::RuleId = crate::RuleId::from_index(777);
    }
    pub mod library {
        pub const EAGER: crate::RuleId = crate::RuleId::from_index(770);
        pub const FUNCTION_VALUES: crate::RuleId = crate::RuleId::from_index(769);
        pub const NAMESPACE: crate::RuleId = crate::RuleId::from_index(766);
        pub const OUT_OF_RANGE: crate::RuleId = crate::RuleId::from_index(771);
        pub const TABLES: crate::RuleId = crate::RuleId::from_index(767);
        pub const TIERS: crate::RuleId = crate::RuleId::from_index(768);
    }
    pub mod machine {
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(899);
    }
    pub mod machine_values {
        pub const FUNCTIONS: crate::RuleId = crate::RuleId::from_index(900);
    }
    pub mod map {
        pub const EMPTY: crate::RuleId = crate::RuleId::from_index(837);
        pub const FUNCTIONS: crate::RuleId = crate::RuleId::from_index(838);
        pub const MERGE: crate::RuleId = crate::RuleId::from_index(841);
        pub const ORDER: crate::RuleId = crate::RuleId::from_index(839);
        pub const UPDATE: crate::RuleId = crate::RuleId::from_index(840);
    }
    pub mod month_day {
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(894);
    }
    pub mod nonzero {
        pub const SIGNATURE: crate::RuleId = crate::RuleId::from_index(848);
        pub const VALUE: crate::RuleId = crate::RuleId::from_index(849);
    }
    pub mod number {
        pub const AGGREGATE: crate::RuleId = crate::RuleId::from_index(774);
        pub const CLAMP: crate::RuleId = crate::RuleId::from_index(775);
        pub const CONVERT: crate::RuleId = crate::RuleId::from_index(772);
        pub const TEXT: crate::RuleId = crate::RuleId::from_index(773);
    }
    pub mod option {
        pub const ALL: crate::RuleId = crate::RuleId::from_index(815);
        pub const FUNCTIONS: crate::RuleId = crate::RuleId::from_index(813);
        pub const NO_EXPECT: crate::RuleId = crate::RuleId::from_index(814);
    }
    pub mod ordering {
        pub const COMPARE: crate::RuleId = crate::RuleId::from_index(845);
        pub const COMPARE_FUNCTIONS: crate::RuleId = crate::RuleId::from_index(846);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(844);
    }
    pub mod records {
        pub const TUPLES: crate::RuleId = crate::RuleId::from_index(847);
    }
    pub mod result {
        pub const ALL: crate::RuleId = crate::RuleId::from_index(816);
        pub const OR_FAIL: crate::RuleId = crate::RuleId::from_index(817);
        pub const PARTITION: crate::RuleId = crate::RuleId::from_index(818);
    }
    pub mod set {
        pub const FUNCTIONS: crate::RuleId = crate::RuleId::from_index(842);
        pub const ORDER: crate::RuleId = crate::RuleId::from_index(843);
    }
    pub mod string {
        pub const CASE: crate::RuleId = crate::RuleId::from_index(805);
        pub const CHARACTER: crate::RuleId = crate::RuleId::from_index(802);
        pub const CLASSES: crate::RuleId = crate::RuleId::from_index(810);
        pub const CODE_POINTS: crate::RuleId = crate::RuleId::from_index(801);
        pub const EMPTY_PART: crate::RuleId = crate::RuleId::from_index(807);
        pub const FUNCTIONS: crate::RuleId = crate::RuleId::from_index(800);
        pub const ORDER: crate::RuleId = crate::RuleId::from_index(804);
        pub const PAD: crate::RuleId = crate::RuleId::from_index(811);
        pub const RANGES: crate::RuleId = crate::RuleId::from_index(806);
        pub const SCALAR: crate::RuleId = crate::RuleId::from_index(803);
        pub const SPLIT: crate::RuleId = crate::RuleId::from_index(808);
        pub const UNICODE: crate::RuleId = crate::RuleId::from_index(812);
        pub const WHITE_SPACE: crate::RuleId = crate::RuleId::from_index(809);
    }
    pub mod tasks {
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(901);
    }
    pub mod time {
        pub const COMPARE: crate::RuleId = crate::RuleId::from_index(896);
        pub const COMPATIBLE: crate::RuleId = crate::RuleId::from_index(859);
        pub const CONSTRAIN: crate::RuleId = crate::RuleId::from_index(858);
        pub const DEFECT: crate::RuleId = crate::RuleId::from_index(856);
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(854);
        pub const FROM: crate::RuleId = crate::RuleId::from_index(860);
        pub const ISO_CALENDAR: crate::RuleId = crate::RuleId::from_index(852);
        pub const LATER: crate::RuleId = crate::RuleId::from_index(895);
        pub const NAMES: crate::RuleId = crate::RuleId::from_index(853);
        pub const NO_OPTIONS: crate::RuleId = crate::RuleId::from_index(857);
        pub const RANGE: crate::RuleId = crate::RuleId::from_index(855);
        pub const TEMPORAL: crate::RuleId = crate::RuleId::from_index(850);
        pub const TEXT: crate::RuleId = crate::RuleId::from_index(861);
        pub const TYPES: crate::RuleId = crate::RuleId::from_index(851);
    }
    pub mod time_of_day {
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(877);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(878);
    }
    pub mod time_zone {
        pub const FROM: crate::RuleId = crate::RuleId::from_index(862);
        pub const ID: crate::RuleId = crate::RuleId::from_index(865);
        pub const OFFSET: crate::RuleId = crate::RuleId::from_index(864);
        pub const RULES: crate::RuleId = crate::RuleId::from_index(863);
    }
    pub mod year_month {
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(893);
    }
    pub mod zoned {
        pub const ADD: crate::RuleId = crate::RuleId::from_index(883);
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(887);
        pub const FROM: crate::RuleId = crate::RuleId::from_index(886);
        pub const MORE: crate::RuleId = crate::RuleId::from_index(888);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(882);
        pub const START_OF_DAY: crate::RuleId = crate::RuleId::from_index(885);
        pub const WITH_TIME_ZONE: crate::RuleId = crate::RuleId::from_index(884);
    }
}
pub mod tasks {
    pub const CAPTURE: crate::RuleId = crate::RuleId::from_index(699);
    pub const PARALLEL: crate::RuleId = crate::RuleId::from_index(702);
    pub mod all {
        pub const FORM: crate::RuleId = crate::RuleId::from_index(679);
        pub const ORDER: crate::RuleId = crate::RuleId::from_index(680);
    }
    pub mod cancel {
        pub const CLEANUP: crate::RuleId = crate::RuleId::from_index(705);
        pub const NO_FORM: crate::RuleId = crate::RuleId::from_index(706);
        pub const OUTSIDE: crate::RuleId = crate::RuleId::from_index(707);
        pub const SCOPE: crate::RuleId = crate::RuleId::from_index(703);
        pub const STOP: crate::RuleId = crate::RuleId::from_index(704);
    }
    pub mod capability {
        pub const HANDLER_FORM: crate::RuleId = crate::RuleId::from_index(677);
        pub const NEEDS: crate::RuleId = crate::RuleId::from_index(674);
        pub const OPERATIONS: crate::RuleId = crate::RuleId::from_index(675);
        pub const REPLACE: crate::RuleId = crate::RuleId::from_index(676);
    }
    pub mod fail {
        pub const CALL_UNMARKED: crate::RuleId = crate::RuleId::from_index(698);
    }
    pub mod first {
        pub const ALL_FAIL: crate::RuleId = crate::RuleId::from_index(683);
        pub const EMPTY: crate::RuleId = crate::RuleId::from_index(685);
        pub const ERROR_ORDER: crate::RuleId = crate::RuleId::from_index(684);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(681);
        pub const RESULT: crate::RuleId = crate::RuleId::from_index(682);
    }
    pub mod limit {
        pub const BELOW_ONE: crate::RuleId = crate::RuleId::from_index(694);
        pub const REQUIRED: crate::RuleId = crate::RuleId::from_index(692);
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(693);
    }
    pub mod memory {
        pub const SEPARATE: crate::RuleId = crate::RuleId::from_index(700);
    }
    pub mod scope {
        pub const NO_HANDLES: crate::RuleId = crate::RuleId::from_index(697);
        pub const NO_OUTLIVE: crate::RuleId = crate::RuleId::from_index(696);
        pub const OWN: crate::RuleId = crate::RuleId::from_index(695);
    }
    pub mod share {
        pub const MACHINES: crate::RuleId = crate::RuleId::from_index(701);
    }
    pub mod signature {
        pub const EXACT: crate::RuleId = crate::RuleId::from_index(678);
    }
    pub mod within {
        pub const CALLER: crate::RuleId = crate::RuleId::from_index(687);
        pub const CLOCK: crate::RuleId = crate::RuleId::from_index(691);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(686);
        pub const LATE_VALUE: crate::RuleId = crate::RuleId::from_index(690);
        pub const LIMIT_FIELD: crate::RuleId = crate::RuleId::from_index(688);
        pub const STOP_POINT: crate::RuleId = crate::RuleId::from_index(689);
    }
}
pub mod types {
    pub const NEVER: crate::RuleId = crate::RuleId::from_index(216);
    pub const NOMINAL: crate::RuleId = crate::RuleId::from_index(203);
    pub const UNIT: crate::RuleId = crate::RuleId::from_index(215);
    pub mod alias {
        pub const NONE: crate::RuleId = crate::RuleId::from_index(221);
    }
    pub mod array {
        pub const LITERAL: crate::RuleId = crate::RuleId::from_index(265);
        pub const SPREAD: crate::RuleId = crate::RuleId::from_index(267);
        pub mod spread {
            pub const COUNT: crate::RuleId = crate::RuleId::from_index(268);
        }
    }
    pub mod brand {
        pub const BUILD: crate::RuleId = crate::RuleId::from_index(245);
        pub const DISTINCT: crate::RuleId = crate::RuleId::from_index(246);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(244);
        pub const INNER: crate::RuleId = crate::RuleId::from_index(248);
        pub mod arith {
            pub const RESULT: crate::RuleId = crate::RuleId::from_index(247);
        }
    }
    pub mod collection {
        pub const EMPTY: crate::RuleId = crate::RuleId::from_index(269);
        pub const ITEMS: crate::RuleId = crate::RuleId::from_index(266);
        pub const KINDS: crate::RuleId = crate::RuleId::from_index(264);
        pub mod empty {
            pub const LITERAL: crate::RuleId = crate::RuleId::from_index(270);
        }
    }
    pub mod conversion {
        pub const NONE: crate::RuleId = crate::RuleId::from_index(204);
    }
    pub mod decimal {
        pub const EXACT: crate::RuleId = crate::RuleId::from_index(212);
        pub const PRECISION: crate::RuleId = crate::RuleId::from_index(213);
    }
    pub mod decl {
        pub const FORM: crate::RuleId = crate::RuleId::from_index(220);
        pub const RECURSIVE: crate::RuleId = crate::RuleId::from_index(222);
        pub const RECURSIVE_SUM: crate::RuleId = crate::RuleId::from_index(223);
    }
    pub mod equality {
        pub const DECIMAL: crate::RuleId = crate::RuleId::from_index(281);
        pub const TIME: crate::RuleId = crate::RuleId::from_index(282);
        pub mod hook {
            pub const NONE: crate::RuleId = crate::RuleId::from_index(284);
        }
    }
    pub mod float {
        pub const IEEE: crate::RuleId = crate::RuleId::from_index(211);
    }
    pub mod function {
        pub const EFFECTS: crate::RuleId = crate::RuleId::from_index(276);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(274);
        pub const VALUE: crate::RuleId = crate::RuleId::from_index(275);
    }
    pub mod generic {
        pub const EQUALITY: crate::RuleId = crate::RuleId::from_index(259);
        pub const EXPLICIT: crate::RuleId = crate::RuleId::from_index(258);
        pub const INFER: crate::RuleId = crate::RuleId::from_index(257);
        pub const NOCLASS: crate::RuleId = crate::RuleId::from_index(255);
        pub const PARAMS: crate::RuleId = crate::RuleId::from_index(254);
        pub mod args {
            pub const COMPLETE: crate::RuleId = crate::RuleId::from_index(256);
        }
    }
    pub mod infer {
        pub const BODY: crate::RuleId = crate::RuleId::from_index(207);
        pub const UNRESOLVED: crate::RuleId = crate::RuleId::from_index(208);
    }
    pub mod int {
        pub const RANGE: crate::RuleId = crate::RuleId::from_index(210);
    }
    pub mod literal {
        pub const TYPE: crate::RuleId = crate::RuleId::from_index(218);
        pub mod int {
            pub const FRACTION: crate::RuleId = crate::RuleId::from_index(219);
        }
    }
    pub mod map {
        pub const DUPLICATE: crate::RuleId = crate::RuleId::from_index(272);
        pub const KEY: crate::RuleId = crate::RuleId::from_index(271);
        pub const ORDER: crate::RuleId = crate::RuleId::from_index(273);
    }
    pub mod nonzero {
        pub const ARGS: crate::RuleId = crate::RuleId::from_index(278);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(277);
        pub const LITERAL: crate::RuleId = crate::RuleId::from_index(279);
        pub const READ: crate::RuleId = crate::RuleId::from_index(280);
    }
    pub mod null {
        pub const NONE: crate::RuleId = crate::RuleId::from_index(206);
    }
    pub mod opaque {
        pub const BUILD: crate::RuleId = crate::RuleId::from_index(250);
        pub const FORM: crate::RuleId = crate::RuleId::from_index(249);
        pub const PATTERN: crate::RuleId = crate::RuleId::from_index(252);
        pub const SPREAD: crate::RuleId = crate::RuleId::from_index(251);
        pub const SUM: crate::RuleId = crate::RuleId::from_index(253);
    }
    pub mod option {
        pub const DEF: crate::RuleId = crate::RuleId::from_index(260);
        pub const WRAP: crate::RuleId = crate::RuleId::from_index(262);
    }
    pub mod ordering {
        pub const SORT: crate::RuleId = crate::RuleId::from_index(283);
    }
    pub mod prelude {
        pub const TIME: crate::RuleId = crate::RuleId::from_index(217);
    }
    pub mod primitive {
        pub const SET: crate::RuleId = crate::RuleId::from_index(209);
    }
    pub mod record {
        pub const BUILD: crate::RuleId = crate::RuleId::from_index(225);
        pub const COMPLETE: crate::RuleId = crate::RuleId::from_index(227);
        pub const EMPTY: crate::RuleId = crate::RuleId::from_index(233);
        pub const FIELDS: crate::RuleId = crate::RuleId::from_index(224);
        pub const READ: crate::RuleId = crate::RuleId::from_index(232);
        pub const SHORTHAND: crate::RuleId = crate::RuleId::from_index(226);
        pub const SPREAD: crate::RuleId = crate::RuleId::from_index(229);
        pub mod field {
            pub const DUPLICATE: crate::RuleId = crate::RuleId::from_index(228);
        }
        pub mod spread {
            pub const FORM: crate::RuleId = crate::RuleId::from_index(231);
            pub const TYPE: crate::RuleId = crate::RuleId::from_index(230);
        }
    }
    pub mod result {
        pub const DEF: crate::RuleId = crate::RuleId::from_index(261);
    }
    pub mod r#static {
        pub const CHECKED: crate::RuleId = crate::RuleId::from_index(200);
        pub const ERASED: crate::RuleId = crate::RuleId::from_index(201);
    }
    pub mod string {
        pub const UTF8: crate::RuleId = crate::RuleId::from_index(214);
    }
    pub mod subtype {
        pub const NONE: crate::RuleId = crate::RuleId::from_index(205);
    }
    pub mod sum {
        pub const FORM: crate::RuleId = crate::RuleId::from_index(235);
        pub const VALUE: crate::RuleId = crate::RuleId::from_index(236);
        pub mod variant {
            pub const EMPTY: crate::RuleId = crate::RuleId::from_index(238);
            pub const NOTYPE: crate::RuleId = crate::RuleId::from_index(237);
        }
    }
    pub mod tuple {
        pub const NONE: crate::RuleId = crate::RuleId::from_index(234);
    }
    pub mod union {
        pub const FORM: crate::RuleId = crate::RuleId::from_index(263);
    }
    pub mod value {
        pub const IMMUTABLE: crate::RuleId = crate::RuleId::from_index(202);
    }
    pub mod variant {
        pub const BUILD: crate::RuleId = crate::RuleId::from_index(241);
        pub const GENERIC: crate::RuleId = crate::RuleId::from_index(243);
        pub const NOFIELDS: crate::RuleId = crate::RuleId::from_index(240);
        pub const QUALIFIED: crate::RuleId = crate::RuleId::from_index(239);
        pub const SPREAD: crate::RuleId = crate::RuleId::from_index(242);
    }
}
