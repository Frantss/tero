import { compile, initSync } from "./compiler/tero_playground.js";

self.onmessage = ({ data }) => {
  if (data.module) {
    initSync({ module: data.module });
    return;
  }
  try {
    const compilation = compile(data.source);
    const problems = compilation.problems.map(({ message, text, from, to }) => ({ message, text, from, to }));
    const javascript = compilation.javascript;
    compilation.free();
    self.postMessage({ id: data.id, javascript, problems });
  } catch (error) {
    self.postMessage({ id: data.id, crashed: true, text: String(error) });
  }
};