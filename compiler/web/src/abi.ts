export const ABI_VERSION = 6;
export const FIRST_STATIC_ADDRESS = 1024;
export const RUNTIME_TABLE_RESERVE = 4096;
export const LINK_SECTION = "tero";
export const ModuleName = {
  Memory: "env",
  Link: "tero_link",
  Host: "tero_host",
  Runtime: "tero_rt",
} as const;
export const Name = {
  Memory: "memory",
  Table: "__indirect_function_table",
  StaticBase: "static_base",
  TableBase: "table_base",
  RuntimeHeapBase: "__heap_base",
} as const;
export const Export = {
  Init: "tero_init",
  Run: "tero_run",
  ExitCode: "tero_exit_code",
  NextDeadline: "tero_next_deadline",
  OpBuffer: "tero_op_buffer",
  OpComplete: "tero_op_complete",
} as const;
export const RunStatus = {
  Done: 0,
  Idle: 1,
  Yield: 2,
  Stalled: 3,
} as const;
export const TaskState = {
  New: 0,
  Ready: 1,
  Running: 2,
  Waiting: 3,
  Done: 4,
} as const;
export const Stream = {
  Stdout: 1,
  Stderr: 2,
} as const;
export const InternalError = {
  NotImplemented: 1,
  Unreachable: 2,
  AbiMismatch: 3,
  Corrupt: 4,
  ZoneRules: 5,
} as const;
export const RUNTIME_RULES = {
  Memory: "memory.defect.memory",
  RecursionStack: "functions.recursion.stack",
  Overflow: "memory.defect.overflow",
  ExitCode: "host.entry.exit_code",
  TaskLimit: "tasks.limit.below_one",
  ExactDuration: "host.clock.exact_duration",
  FirstEmpty: "tasks.first.empty",
  FirstErrorOrder: "tasks.first.error_order",
  LateValue: "tasks.within.late_value",
  ClockNotPositive: "host.clock.not_positive",
  AfterNotPositive: "machines.after.not_positive",
  SameMoment: "machines.after.same_moment",
  AlreadyEnded: "machines.done.already_ended",
  OtherRegion: "machines.capability.other_region",
  Stalled: "host.run.stalled",
} as const;
export const HOST_IMPORTS = ["write", "defect", "explicit_defect", "undecided", "internal_error", "steady_now", "wall_now", "op_start", "op_cancel"] as const;
export const OutputKind = {
  Module: 0,
  Diagnostics: 1,
  BadInput: 2,
} as const;
export interface CompilerExports {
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
