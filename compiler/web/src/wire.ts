import type { CompileResult, Diagnostic } from "./protocol.ts";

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

export function encodeProject(files: Record<string, string>): Uint8Array {
  const encoder = new TextEncoder();
  const parts: Uint8Array[] = [];
  const paths = Object.keys(files).sort();
  const count = new Uint8Array(4);
  new DataView(count.buffer).setUint32(0, paths.length, true);
  parts.push(count);
  for (const path of paths) {
    for (const text of [path, files[path]]) {
      const bytes = encoder.encode(text);
      const len = new Uint8Array(4);
      new DataView(len.buffer).setUint32(0, bytes.length, true);
      parts.push(len, bytes);
    }
  }
  const total = parts.reduce((sum, part) => sum + part.length, 0);
  const joined = new Uint8Array(total);
  let offset = 0;
  for (const part of parts) {
    joined.set(part, offset);
    offset += part.length;
  }
  return joined;
}

export function compileWith(compiler: CompilerExports, files: Record<string, string>): CompileResult {
  const input = encodeProject(files);
  const address = compiler.tero_alloc(input.length);
  new Uint8Array(compiler.memory.buffer, address, input.length).set(input);
  const record = compiler.tero_compile(address, input.length);
  compiler.tero_free(address, input.length);
  const view = new DataView(compiler.memory.buffer, record, 16);
  const kind = view.getUint32(0, true);
  const data = view.getUint32(4, true);
  const len = view.getUint32(8, true);
  const bytes = new Uint8Array(compiler.memory.buffer, data, len).slice();
  compiler.tero_output_free(record);
  if (kind === OutputKind.Module) {
    return { ok: true, module: bytes };
  }
  const text = new TextDecoder().decode(bytes);
  if (kind === OutputKind.Diagnostics) {
    return { ok: false, diagnostics: JSON.parse(text) as Diagnostic[] };
  }
  return {
    ok: false,
    diagnostics: [
      { kind: "internal", rule: null, path: null, start: null, end: null, message: text, labels: [] },
    ],
  };
}
