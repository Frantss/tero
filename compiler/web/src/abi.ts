export const ABI_VERSION = 1;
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
export const Stream = {
  Stdout: 1,
  Stderr: 2,
} as const;
export const InternalError = {
  NotImplemented: 1,
  Unreachable: 2,
  AbiMismatch: 3,
  Corrupt: 4,
} as const;
export const RUNTIME_RULES = {
  Memory: "memory.defect.memory",
  RecursionStack: "functions.recursion.stack",
  Overflow: "memory.defect.overflow",
  ExitCode: "host.entry.exit_code",
  TaskLimit: "tasks.limit.below_one",
  ExactDuration: "host.clock.exact_duration",
} as const;
export const HOST_IMPORTS = ["write", "defect", "internal_error", "steady_now", "wall_now", "op_start", "op_cancel"] as const;
