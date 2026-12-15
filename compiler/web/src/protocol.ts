import type { CompileResult } from "./abi.ts";
export type { CompileResult, Diagnostic, DiagnosticKind, Label, Position } from "./abi.ts";

export interface Site {
  path: string;
  line: number;
  column: number;
}

export interface DefectReport {
  rule: string;
  site: Site | null;
  reason?: string;
}

export type OutputStream = "stdout" | "stderr";

export type RunEnd =
  | { kind: "exit"; code: number }
  | { kind: "undecided"; undecided: { rule: string; site: Site | null } }
  | { kind: "defect"; defect: DefectReport }
  | { kind: "stopped" }
  | { kind: "error"; message: string };

export type CompileRequest = { type: "compile"; id: number; files: Record<string, string> };
export type CompileReply = { type: "compiled"; id: number; result: CompileResult; discard?: true; memoryBytes?: number };

export type RunRequest =
  | { type: "run"; program: Uint8Array; runtime: WebAssembly.Module | null; fuel: number }
  | { type: "stop" };

export type RunMessage =
  | { type: "output"; stream: OutputStream; text: string }
  | { type: "end"; end: RunEnd; memoryBytes?: number; peakProgramBytes?: number };
