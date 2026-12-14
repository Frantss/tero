use std::path::Path;
use std::process::Command;

#[test]
fn retained_versions_fit_with_both_copy_spaces_and_forwarding_scratch() {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("runtime-target");
    let build = Command::new(env!("CARGO"))
        .args([
            "build",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "web",
            "-p",
            "tero_rt",
            "-p",
            "tero_web",
            "--target-dir",
        ])
        .arg(&target)
        .status()
        .unwrap();
    assert!(build.success());
    let run = Command::new("node")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web"))
        .args(["--input-type=module", "-e", r#"
import { readFileSync } from "node:fs";
import { compileWith } from "./src/wire.ts";
import { runProgram } from "./src/host.ts";
import { withMain } from "./test/programs.ts";

const load = name => new WebAssembly.Module(readFileSync(process.argv[1] + "/" + name + ".wasm"));
const compiler = new WebAssembly.Instance(load("tero_web")).exports;
const built = compileWith(compiler, withMain(`from "@tero/host" import { Console, native_console };
type St = { c: Int, log: Array<String> };
fn go(n: Int, s: St, olds: Array<St>) -> Array<St> {
  return match n { 0i => Array.append(olds, s), _ => go(n - 1i, St { ...s, c: s.c + 1i, log: Array.append(s.log, "e{n}") }, Array.append(olds, s)) };
}
fn main() -> ExitCode {
  with native_console();
  let all = go(400i, St { c: 0i, log: [] }, []);
  let t = Int.sum(Array.map(all, (s) => Array.length(s.log)));
  Console.print("{t}");
  return ExitCode.Success;
}
`));
if (!built.ok) throw Error(JSON.stringify(built.diagnostics));
WebAssembly.Memory = class extends WebAssembly.Memory {
  constructor(options) { super({ ...options, maximum: 256 }); }
};
const end = await runProgram({
  program: new WebAssembly.Module(built.module), runtime: load("tero_rt"), fuel: 1000,
  output(_, text) { process.stdout.write(text); },
  stop: new AbortController().signal, pause: async () => {},
});
if (end.kind !== "exit" || end.code !== 0) throw Error(JSON.stringify(end));
"#])
        .arg(target.join("wasm32-unknown-unknown/web"))
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "[memory.scope.free] {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(run.stdout, b"80200\n", "[memory.value.semantics]");
}
