self.onmessage = ({ data }) => {
  console.log = (...values) => self.postMessage({ kind: "line", text: values.join(" ") });
  try {
    new Function(data.javascript)();
    self.postMessage({ kind: "finished" });
  } catch (error) {
    self.postMessage({ kind: "failed", text: error instanceof Error ? error.message : String(error) });
  }
};