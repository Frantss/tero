use std::fmt::Write;

use crate::wire::OutputKind;
use tero_abi::{
    ABI_VERSION, FIRST_STATIC_ADDRESS, HostImport, InternalError, RUNTIME_TABLE_RESERVE, RunStatus,
    RuntimeRule, Stream, export, module, name, task_state,
};

pub fn render_typescript() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "export const ABI_VERSION = {ABI_VERSION};");
    let _ = writeln!(
        out,
        "export const FIRST_STATIC_ADDRESS = {FIRST_STATIC_ADDRESS};"
    );
    let _ = writeln!(
        out,
        "export const RUNTIME_TABLE_RESERVE = {RUNTIME_TABLE_RESERVE};"
    );
    let _ = writeln!(
        out,
        "export const LINK_SECTION = \"{}\";",
        name::LINK_SECTION
    );
    object_of_strings(
        &mut out,
        "ModuleName",
        &[
            ("Memory", module::MEMORY),
            ("Link", module::LINK),
            ("Host", module::HOST),
            ("Runtime", module::RUNTIME),
        ],
    );
    object_of_strings(
        &mut out,
        "Name",
        &[
            ("Memory", name::MEMORY),
            ("Table", name::TABLE),
            ("StaticBase", name::STATIC_BASE),
            ("TableBase", name::TABLE_BASE),
            ("RuntimeHeapBase", name::RUNTIME_HEAP_BASE),
        ],
    );
    object_of_strings(
        &mut out,
        "Export",
        &[
            ("Init", export::INIT),
            ("Run", export::RUN),
            ("ExitCode", export::EXIT_CODE),
            ("NextDeadline", export::NEXT_DEADLINE),
            ("OpBuffer", export::OP_BUFFER),
            ("OpComplete", export::OP_COMPLETE),
        ],
    );
    object_of_numbers(
        &mut out,
        "RunStatus",
        &[
            ("Done", RunStatus::Done as i32),
            ("Idle", RunStatus::Idle as i32),
            ("Yield", RunStatus::Yield as i32),
            ("Stalled", RunStatus::Stalled as i32),
        ],
    );
    object_of_numbers(
        &mut out,
        "TaskState",
        &[
            ("New", task_state::NEW as i32),
            ("Ready", task_state::READY as i32),
            ("Running", task_state::RUNNING as i32),
            ("Waiting", task_state::WAITING as i32),
            ("Done", task_state::DONE as i32),
        ],
    );
    object_of_numbers(
        &mut out,
        "Stream",
        &[
            ("Stdout", Stream::Stdout as i32),
            ("Stderr", Stream::Stderr as i32),
        ],
    );
    object_of_numbers(
        &mut out,
        "InternalError",
        &[
            ("NotImplemented", InternalError::NotImplemented as i32),
            ("Unreachable", InternalError::Unreachable as i32),
            ("AbiMismatch", InternalError::AbiMismatch as i32),
            ("Corrupt", InternalError::Corrupt as i32),
            ("ZoneRules", InternalError::ZoneRules as i32),
        ],
    );
    let rules: Vec<(String, &str)> = RuntimeRule::ALL
        .iter()
        .map(|rule| (format!("{rule:?}"), rule.id()))
        .collect();
    let rules: Vec<(&str, &str)> = rules.iter().map(|(key, id)| (key.as_str(), *id)).collect();
    object_of_strings(&mut out, "RUNTIME_RULES", &rules);
    let _ = write!(out, "export const HOST_IMPORTS = [");
    for (index, import) in HostImport::ALL.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        let _ = write!(out, "\"{}\"", import.spec().name);
    }
    out.push_str("] as const;\n");
    object_of_numbers(
        &mut out,
        "OutputKind",
        &[
            ("Module", OutputKind::Module as i32),
            ("Diagnostics", OutputKind::Diagnostics as i32),
            ("BadInput", OutputKind::BadInput as i32),
        ],
    );
    out.push_str(
        r#"export interface CompilerExports {
  memory: WebAssembly.Memory;
  tero_alloc(len: number): number;
  tero_free(address: number, capacity: number): void;
  tero_compile(input: number, len: number): number;
  tero_output_free(record: number): void;
}

export interface Position {
  line: number;
  column: number;
  offset: number;
}

export interface Label {
  path: string | null;
  start: Position | null;
  end: Position | null;
  message: string;
}

export type DiagnosticKind = "rule" | "undecided" | "unsupported" | "not_implemented" | "internal";

export interface Diagnostic {
  kind: DiagnosticKind;
  rule: string | null;
  path: string | null;
  start: Position | null;
  end: Position | null;
  message: string;
  labels: Label[];
}

export type CompileResult =
  | { ok: true; module: Uint8Array }
  | { ok: false; diagnostics: Diagnostic[] };
"#,
    );
    out
}

fn object_of_strings(out: &mut String, object: &str, entries: &[(&str, &str)]) {
    let _ = writeln!(out, "export const {object} = {{");
    for (key, value) in entries {
        let _ = writeln!(out, "  {key}: \"{value}\",");
    }
    out.push_str("} as const;\n");
}

fn object_of_numbers(out: &mut String, object: &str, entries: &[(&str, i32)]) {
    let _ = writeln!(out, "export const {object} = {{");
    for (key, value) in entries {
        let _ = writeln!(out, "  {key}: {value},");
    }
    out.push_str("} as const;\n");
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn typescript_abi_is_current() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/src/abi.ts");
        let rendered = render_typescript();
        if std::env::var_os("TERO_REGENERATE").is_some() {
            std::fs::write(&path, &rendered).expect("abi.ts is written");
        }
        let current = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            current == rendered,
            "web/src/abi.ts is stale: run TERO_REGENERATE=1 cargo test -p tero_web"
        );
    }
}
