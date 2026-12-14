import { ABI_VERSION, RUNTIME_RULES } from "../src/abi.ts";

export type Scenario = "exit" | "failure" | "defect" | "overflow" | "forever" | "trap" | "internal" | "yield" | "stalled" | "idle";

export const site = { path: "app/main.tero", line: 4, column: 3 };

function unsigned(value: number): number[] {
  const bytes: number[] = [];
  do {
    const byte = value & 127;
    value = Math.floor(value / 128);
    bytes.push(byte | (value ? 128 : 0));
  } while (value);
  return bytes;
}

function signed(value: number): number[] {
  const bytes: number[] = [];
  for (;;) {
    const byte = value & 127;
    value >>= 7;
    const done = (value === 0 && !(byte & 64)) || (value === -1 && !!(byte & 64));
    bytes.push(byte | (done ? 0 : 128));
    if (done) return bytes;
  }
}

function text(value: string): number[] {
  const bytes = [...new TextEncoder().encode(value)];
  return [...unsigned(bytes.length), ...bytes];
}

function section(id: number, bytes: number[]): number[] {
  return [id, ...unsigned(bytes.length), ...bytes];
}

function vector(items: number[][]): number[] {
  return [...unsigned(items.length), ...items.flat()];
}

const integer = (value: number) => [0x41, ...signed(value)];
const global = (index: number) => [0x23, index];
const call = (index: number) => [0x10, index];
const signature = (params: number, result: boolean) =>
  [0x60, params, ...Array<number>(params).fill(0x7f), result ? 1 : 0, ...(result ? [0x7f] : [])];

export function fixture(scenario: Scenario = "exit", abi = ABI_VERSION): Uint8Array<ArrayBuffer> {
  const message = scenario === "failure" ? "StartFailure.MissingConfig\n" : "Hello, Tero\n";
  const bytes = [...new TextEncoder().encode(message)];
  const staticSize = 64 + bytes.length;
  const host = (name: string, type: number) => [...text("tero_host"), ...text(name), 0, type];
  const runtime = (name: string, type: number) => [...text("tero_rt"), ...text(name), 0, type];
  const imports = [
    [...text("env"), ...text("memory"), 2, 0, 64],
    [...text("env"), ...text("__indirect_function_table"), 1, 0x70, 0, 0],
    [...text("tero_link"), ...text("static_base"), 3, 0x7f, 0],
    [...text("tero_link"), ...text("table_base"), 3, 0x7f, 0],
    host("write", 0), host("defect", 1), host("internal_error", 2),
    runtime("rt_init", 3), runtime("rt_run", 3), runtime("rt_exit_code", 4), runtime("rt_set_exit", 2),
  ];
  const store = (offset: number, value: number[]) => [...global(0), ...value, 0x36, 2, offset];
  const init = [
    ...store(0, integer(ABI_VERSION)),
    ...store(4, global(0)),
    ...store(8, [...global(0), ...integer(staticSize), 0x6a]),
    ...store(12, global(1)), ...store(16, integer(1)), ...store(20, global(1)),
    ...global(0), ...call(3), 0x45,
  ];
  const write = [
    ...integer(scenario === "failure" ? 2 : 1),
    ...global(0), ...integer(64), 0x6a, ...integer(bytes.length), ...call(0),
  ];
  let main = [...write];
  switch (scenario) {
    case "defect": main.push(...integer(3), ...integer(0), ...call(1), 0); break;
    case "overflow": main.push(...call(10)); break;
    case "forever": main.push(0x12, 11); break;
    case "trap": main.push(0); break;
    case "internal": main.push(...integer(4), ...call(2), 0); break;
    default: main.push(...integer(scenario === "failure" ? 1 : 0), ...call(6));
  }
  main.push(...integer(0));
  if (scenario === "overflow") main = [...call(10)];
  const status = scenario === "yield" ? 2 : scenario === "stalled" ? 3 : scenario === "idle" ? 1 : null;
  const bodies = [
    init,
    status === null ? [0x20, 0, ...call(4)] : integer(status),
    call(5),
    main,
    [0x12, 11],
  ].map((instructions) => {
    const body = [0, ...instructions, 0x0b];
    return [...unsigned(body.length), ...body];
  });
  const link = JSON.stringify({
    abi, static_size: staticSize, table_size: 1, rules: Object.values(RUNTIME_RULES), sites: [site],
  });
  return new Uint8Array([
    0, 97, 115, 109, 1, 0, 0, 0,
    ...section(1, vector([signature(3, false), signature(2, false), signature(1, false), signature(1, true), signature(0, true)])),
    ...section(2, vector(imports)),
    ...section(3, vector([[4], [3], [4], [4], [4]])),
    ...section(7, vector([
      [...text("tero_init"), 0, 7], [...text("tero_run"), 0, 8], [...text("tero_exit_code"), 0, 9],
    ])),
    ...section(9, vector([[0, ...global(1), 0x0b, 1, 10]])),
    ...section(10, vector(bodies)),
    ...section(11, vector([[0, ...global(0), ...integer(64), 0x6a, 0x0b, ...unsigned(bytes.length), ...bytes]])),
    ...section(0, [...text("tero"), ...new TextEncoder().encode(link)]),
  ]);
}

export function pendingOperation(): Uint8Array<ArrayBuffer> {
  const link = JSON.stringify({
    abi: ABI_VERSION, static_size: 64, table_size: 1, rules: Object.values(RUNTIME_RULES), sites: [site],
  });
  const imports = [
    [...text("env"), ...text("memory"), 2, 0, 64],
    [...text("env"), ...text("__indirect_function_table"), 1, 0x70, 0, 0],
    [...text("tero_link"), ...text("static_base"), 3, 0x7f, 0],
    [...text("tero_link"), ...text("table_base"), 3, 0x7f, 0],
    ...["rt_init", "rt_run", "rt_exit_code", "rt_next_deadline", "rt_op_begin", "rt_op_buffer", "rt_op_complete"]
      .map((name, i) => [...text("tero_rt"), ...text(name), 0, [0, 0, 1, 2, 3, 3, 4][i]]),
    [...text("tero_host"), ...text("op_start"), 0, 5],
    [...text("tero_host"), ...text("write"), 0, 6],
  ];
  const store = (offset: number, value: number[]) => [...global(0), ...value, 0x36, 2, offset];
  const registers = global(2);
  const response = global(3);
  const init = [
    ...store(0, integer(ABI_VERSION)), ...store(4, global(0)),
    ...store(8, [...global(0), ...integer(64), 0x6a]), ...store(12, global(1)),
    ...store(16, integer(1)), ...store(20, global(1)),
    ...global(0), ...call(0), 0x24, 2, ...integer(0),
  ];
  const main = [
    ...response, 0x45, 0x04, 0x7f,
    ...registers, 0x28, 2, 0, 0x24, 3,
    ...registers, ...response, ...integer(16), 0x6a, 0x36, 2, 0,
    ...integer(7), ...response, ...integer(0), ...call(4), ...global(0), ...integer(4), ...call(7),
    ...integer(1), 0x05,
    ...integer(1), ...response, 0x28, 2, 0, ...response, 0x28, 2, 4, ...call(8),
    ...response, 0x28, 2, 8, 0x0b,
  ];
  const bodies = [init, main].map((instructions) => {
    const body = [0, ...instructions, 0x0b];
    return [...unsigned(body.length), ...body];
  });
  return new Uint8Array([
    0, 97, 115, 109, 1, 0, 0, 0,
    ...section(1, vector([
      signature(1, true), signature(0, true), [0x60, 0, 1, 0x7e], signature(2, true),
      signature(2, false), signature(4, false), signature(3, false),
    ])),
    ...section(2, vector(imports)), ...section(3, vector([[1], [1]])),
    ...section(6, vector([[0x7f, 1, ...integer(0), 0x0b], [0x7f, 1, ...integer(0), 0x0b]])),
    ...section(7, vector([
      [...text("tero_init"), 0, 9], [...text("tero_run"), 0, 1], [...text("tero_exit_code"), 0, 2],
      [...text("tero_next_deadline"), 0, 3], [...text("tero_op_buffer"), 0, 5], [...text("tero_op_complete"), 0, 6],
    ])),
    ...section(9, vector([[0, ...global(1), 0x0b, 1, 10]])),
    ...section(10, vector(bodies)),
    ...section(0, [...text("tero"), ...new TextEncoder().encode(link)]),
  ]);
}
export function clockFixture(source: string): Uint8Array<ArrayBuffer> {
  const build = Bun.spawnSync(["cargo", "run", "-q", "-p", "tero_wasm", "--example", "clock_fixture"], {
    cwd: new URL("../../", import.meta.url).pathname,
    stdin: new TextEncoder().encode(source),
  });
  if (!build.success) throw new Error(build.stderr.toString());
  return new Uint8Array(build.stdout);
}