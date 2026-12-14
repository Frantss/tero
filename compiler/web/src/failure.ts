import type { CompileResult } from "./abi.ts";

export function internalFailure(message: string): CompileResult {
  return {
    ok: false,
    diagnostics: [{
      kind: "internal", rule: null, path: null, start: null, end: null,
      message, labels: [],
    }],
  };
}

export function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
