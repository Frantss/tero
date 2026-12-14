import { OutputKind } from "./abi.ts";
import type { CompilerExports, CompileResult, Diagnostic } from "./abi.ts";

export type { CompilerExports } from "./abi.ts";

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
  let record: number;
  try {
    new Uint8Array(compiler.memory.buffer, address, input.length).set(input);
    record = compiler.tero_compile(address, input.length);
  } finally {
    compiler.tero_free(address, input.length);
  }
  let kind: number;
  let bytes: Uint8Array;
  try {
    const view = new DataView(compiler.memory.buffer, record, 16);
    kind = view.getUint32(0, true);
    const data = view.getUint32(4, true);
    const len = view.getUint32(8, true);
    bytes = new Uint8Array(compiler.memory.buffer, data, len).slice();
  } finally {
    compiler.tero_output_free(record);
  }
  if (kind === OutputKind.Module) {
    return { ok: true, module: bytes };
  }
  const text = new TextDecoder().decode(bytes);
  if (kind === OutputKind.Diagnostics) {
    return { ok: false, diagnostics: JSON.parse(text) as Diagnostic[] };
  }
  if (kind !== OutputKind.BadInput) throw new Error(`unknown compiler output kind ${kind}`);
  return {
    ok: false,
    diagnostics: [
      { kind: "internal", rule: null, path: null, start: null, end: null, message: text, labels: [] },
    ],
  };
}
