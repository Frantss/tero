export async function loadWasm(url: URL): Promise<WebAssembly.Module> {
  if (url.protocol === "file:") {
    const bun = (globalThis as unknown as {
      Bun?: { file(url: URL): { arrayBuffer(): Promise<ArrayBuffer> } };
    }).Bun;
    if (bun) return WebAssembly.compile(await bun.file(url).arrayBuffer());
  }
  const response = await fetch(url);
  if (!response.ok) throw new Error(`could not load ${url.pathname}: HTTP ${response.status}`);
  return WebAssembly.compile(await response.arrayBuffer());
}
