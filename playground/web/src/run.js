export const RUN_TIME_LIMIT_MILLISECONDS = 2000;

export function runInWorker(createWorker, javascript, onLine = () => {}) {
  return new Promise((resolve) => {
    const worker = createWorker();
    const lines = [];
    const finish = (outcome) => {
      clearTimeout(timer);
      worker.terminate();
      resolve({ lines, ...outcome });
    };
    const timer = setTimeout(
      () => finish({ status: "stopped", error: `stopped after ${RUN_TIME_LIMIT_MILLISECONDS / 1000} seconds` }),
      RUN_TIME_LIMIT_MILLISECONDS,
    );
    worker.onmessage = ({ data }) => {
      if (data.kind === "line") {
        lines.push(data.text);
        onLine(data.text);
      } else if (data.kind === "finished") {
        finish({ status: "finished" });
      } else {
        finish({ status: "failed", error: data.text });
      }
    };
    worker.onerror = (event) => {
      event.preventDefault?.();
      finish({ status: "failed", error: event.message ?? "the program crashed" });
    };
    worker.postMessage({ javascript });
  });
}