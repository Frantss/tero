import { basicSetup, EditorView } from "codemirror";
import { keymap } from "@codemirror/view";
import { linter, lintGutter } from "@codemirror/lint";
import { tero } from "./tero-language.js";
import { runInWorker } from "./run.js";
import { readSharedSource, writeSharedSource } from "./share.js";

const elements = {
  editor: document.querySelector("#editor"),
  examples: document.querySelector("#examples"),
  run: document.querySelector("#run"),
  share: document.querySelector("#share"),
  status: document.querySelector("#status"),
  output: document.querySelector("#output"),
  javascript: document.querySelector("#javascript"),
  tabs: document.querySelectorAll("[role=tab]"),
};

const IDLE_STATUS = "Press Run to compile and run the program.";

const compilerModule = await WebAssembly.compileStreaming(fetch("tero.wasm"));
const examples = await (await fetch("examples.json")).json();
const compiler = createCompiler();
let latestCompilation = { javascript: undefined, problems: [] };
let running = false;

const view = new EditorView({
  parent: elements.editor,
  doc: (await readSharedSource()) ?? exampleSource("hello"),
  extensions: [
    keymap.of([{ key: "Mod-Enter", run: () => (run(), true) }]),
    basicSetup,
    tero,
    lintGutter(),
    linter(checkSource, { delay: 300 }),
    EditorView.updateListener.of((update) => {
      if (!update.docChanged) return;
      elements.share.textContent = "Share";
      if (!running) showStatus("idle", IDLE_STATUS);
    }),
  ],
});

for (const example of examples) {
  elements.examples.add(new Option(example.name, example.name));
}
elements.examples.addEventListener("change", () => {
  const source = exampleSource(elements.examples.value);
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: source } });
  elements.output.textContent = "";
  history.replaceState(null, "", location.pathname);
});
elements.run.addEventListener("click", run);
elements.share.addEventListener("click", share);
for (const tab of elements.tabs) tab.addEventListener("click", () => selectTab(tab));

async function checkSource(editorView) {
  latestCompilation = await compiler.compile(editorView.state.doc.toString());
  elements.javascript.textContent = latestCompilation.javascript ?? "";
  return latestCompilation.problems.map((problem) => ({
    from: Math.min(problem.from, editorView.state.doc.length),
    to: Math.min(Math.max(problem.to, problem.from + 1), editorView.state.doc.length),
    severity: "error",
    message: problem.message,
  }));
}

async function run() {
  if (running) return;
  running = true;
  elements.run.disabled = true;
  selectTab(elements.tabs[0]);
  elements.output.textContent = "";
  try {
    latestCompilation = await compiler.compile(view.state.doc.toString());
    elements.javascript.textContent = latestCompilation.javascript ?? "";
    if (latestCompilation.javascript === undefined) {
      showStatus("failed", "The program has errors.");
      elements.output.textContent = latestCompilation.problems.map((problem) => problem.text).join("\n");
      return;
    }
    showStatus("running", "Running…");
    const outcome = await runInWorker(
      () => new Worker("run-worker.js"),
      latestCompilation.javascript,
      (line) => elements.output.append(`${line}\n`),
    );
    if (outcome.status === "finished") showStatus("finished", "Finished.");
    else if (outcome.status === "stopped") showStatus("failed", `Stopped: the program ran for more than 2 seconds.`);
    else showStatus("failed", `The program failed: ${outcome.error}`);
  } finally {
    running = false;
    elements.run.disabled = false;
  }
}

async function share() {
  await writeSharedSource(view.state.doc.toString());
  try {
    await navigator.clipboard.writeText(location.href);
    elements.share.textContent = "Link copied";
  } catch {
    elements.share.textContent = "Link in address bar";
  }
}

function selectTab(selected) {
  for (const tab of elements.tabs) {
    const isSelected = tab === selected;
    tab.setAttribute("aria-selected", String(isSelected));
    document.getElementById(tab.getAttribute("aria-controls")).hidden = !isSelected;
  }
}

function showStatus(kind, text) {
  elements.status.dataset.kind = kind;
  elements.status.textContent = text;
}

function exampleSource(name) {
  return examples.find((example) => example.name === name)?.source ?? "";
}

function createCompiler() {
  let worker = startWorker();
  let nextId = 0;
  const pending = new Map();

  function startWorker() {
    const started = new Worker("compiler-worker.js", { type: "module" });
    started.postMessage({ module: compilerModule });
    started.onmessage = ({ data }) => {
      const resolve = pending.get(data.id);
      pending.delete(data.id);
      if (!data.crashed) {
        resolve({ javascript: data.javascript ?? undefined, problems: data.problems });
        return;
      }
      worker.terminate();
      worker = startWorker();
      resolve({
        javascript: undefined,
        problems: [{ message: "The compiler crashed on this program.", text: `The compiler crashed: ${data.text}`, from: 0, to: 0 }],
      });
    };
    return started;
  }

  return {
    compile(source) {
      const id = nextId++;
      return new Promise((resolve) => {
        pending.set(id, resolve);
        worker.postMessage({ id, source });
      });
    },
  };
}