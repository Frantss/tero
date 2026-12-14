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

export interface Site {
  path: string;
  line: number;
  column: number;
}

export interface DefectReport {
  rule: string;
  site: Site | null;
}

export type OutputStream = "stdout" | "stderr";

export type RunEnd =
  | { kind: "exit"; code: number }
  | { kind: "defect"; defect: DefectReport }
  | { kind: "stopped" }
  | { kind: "stalled" }
  | { kind: "error"; message: string };

export type CompileRequest = { type: "compile"; id: number; files: Record<string, string> };
export type CompileReply = { type: "compiled"; id: number; result: CompileResult };

export type RunRequest =
  | { type: "run"; program: Uint8Array; runtime: WebAssembly.Module | null; fuel: number }
  | { type: "stop" };

export type RunMessage =
  | { type: "output"; stream: OutputStream; text: string }
  | { type: "end"; end: RunEnd };
