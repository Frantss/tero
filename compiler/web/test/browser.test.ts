import { recoveryTimeout } from "./timeout.ts";
import { expect, test } from "bun:test";
import { existsSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { chromium } from "playwright-core";
import { createServer, preview } from "vite";
import { fixture, clockFixture } from "./fixtures.ts";
import {
  deep, errors as sourceErrors, expected, expectedRun, forever, hoard, largeSource, manyArms, programFiles, programNames, variant, withMain,
} from "./programs.ts";
import type { RunEnd } from "../src/index.ts";

function ending(end: RunEnd): string {
  switch (end.kind) {
    case "exit": return `exit ${end.code}`;
    case "undecided":
    case "defect": {
      const { rule, site } = end.kind === "defect" ? end.defect : end.undecided;
      return `${end.kind} [${rule}]${site ? ` at ${site.path}:${site.line}:${site.column}` : ""}`;
    }
    default: return end.kind;
  }
}

function installedBrowser(): string | undefined {
  if (process.env.TERO_BROWSER && existsSync(process.env.TERO_BROWSER)) return process.env.TERO_BROWSER;
  const cache = `${homedir()}/Library/Caches/ms-playwright`;
  if (existsSync(cache)) {
    for (const entry of readdirSync(cache).sort().reverse()) {
      for (const executable of [
        "chrome-headless-shell-mac-arm64/chrome-headless-shell",
        "chrome-mac-arm64/Chromium.app/Contents/MacOS/Chromium",
      ]) {
        const path = `${cache}/${entry}/${executable}`;
        if (existsSync(path)) return path;
      }
    }
  }
  const chrome = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
  return existsSync(chrome) ? chrome : undefined;
}

const executablePath = installedBrowser();
if (!executablePath) console.log("Browser tests skipped: no installed Playwright/Puppeteer Chromium or Chrome; no browser downloaded");

test.skipIf(!executablePath)("Vite example: real source, diagnostics, stdout, defects, Stop, and production assets", async () => {
  const root = new URL("../example", import.meta.url).pathname;
  const server = await createServer({ root, server: { host: "127.0.0.1", port: 0 }, logLevel: "error" });
  const browser = await chromium.launch({ executablePath, headless: true });
  let production: Awaited<ReturnType<typeof preview>> | undefined;
  try {
    await server.listen();
    const url = server.resolvedUrls?.local[0];
    if (!url) throw new Error("Vite did not provide a URL");
    const page = await browser.newPage();
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    await page.goto(url);
    expect(await page.locator("#output").textContent()).toBe("Ready.");
    await page.locator("#source").fill("§");
    await page.getByRole("button", { name: "Run", exact: true }).click();
    await page.waitForFunction(() => document.querySelector("#output")?.textContent?.includes("app/main.tero"));
    expect(await page.locator("#output").textContent()).toContain("[");
    await page.waitForFunction(() => !(document.querySelector("#run") as HTMLButtonElement).disabled);

    const outputText = async () => await page.locator("#output").textContent();
    const runSource = async (main: string, until: string) => {
      await page.waitForFunction(() => !(document.querySelector("#run") as HTMLButtonElement).disabled);
      await page.locator("#source").fill(main);
      await page.getByRole("button", { name: "Run", exact: true }).click();
      await page.waitForFunction((text) => document.querySelector("#output")?.textContent?.includes(text), until);
    };

    const hello = programFiles("hello");
    const compileMilliseconds = await page.evaluate(async (files) => {
      const path = "/main.ts";
      const app = await import(path) as { compileAndRun(files: Record<string, string>): Promise<number> };
      return await app.compileAndRun(files);
    }, hello);
    expect(await outputText()).toBe(`${expected("hello").stdout}exit ${expected("hello").exit}\n`);

    const compileAndRun = async (files: Record<string, string>) => page.evaluate(async (values) => {
      const path = "/main.ts";
      const app = await import(path) as { compileAndRun(files: Record<string, string>): Promise<number> };
      return await app.compileAndRun(values);
    }, files);
    const compileTimes: Record<string, number> = {};
    for (const name of programNames()) {
      compileTimes[name] = await compileAndRun(programFiles(name));
      const wanted = expectedRun(name);
      expect({ name, output: await outputText() }).toEqual({ name, output: `${wanted.stdout}${wanted.stderr}${ending(wanted.end)}\n` });
    }

    await compileAndRun(withMain(`fn main() -> ExitCode {
  let id = 7i;
  return Never.unreachable("café {id} 🐦");
}`));
    expect(await outputText()).toBe("defect [memory.defect.explicit] at app/main.tero:3:10: café 7 🐦\n");

    await compileAndRun(withMain(deep));
    expect(await outputText()).toBe("diving\ndefect [functions.recursion.stack]\n");
    await compileAndRun(withMain(hoard));
    expect(await outputText()).toMatch(/^hoarding\ndefect \[memory\.defect\.memory\] at app\/main\.tero:\d+:\d+\n$/);
    const largeStarted = Date.now();
    await compileAndRun(withMain(largeSource(2 * 1024 * 1024)));
    const largeMilliseconds = Date.now() - largeStarted;
    expect(await outputText()).toBe("11\nexit 0\n");
    const limited = await page.evaluate(async ({ slow, quick }) => {
      const path = "/main.ts";
      const app = await import(path) as { compileTwiceWithLimit(slow: Record<string, string>, quick: Record<string, string>): Promise<unknown> };
      return await app.compileTwiceWithLimit(slow, quick);
    }, { slow: withMain(largeSource(2 * 1024 * 1024)), quick: programFiles("hello") }) as [
      { ok: boolean; diagnostics?: { kind: string; message: string }[] }, { ok: boolean },
    ];
    expect(limited[0].ok).toBe(false);
    expect(limited[0].diagnostics).toHaveLength(1);
    expect(limited[0].diagnostics?.[0].kind).toBe("internal");
    expect(limited[0].diagnostics?.[0].message).toContain(`did not answer within ${recoveryTimeout} ms`);
    expect(limited[1].ok).toBe(true);
    await compileAndRun(withMain(manyArms(3000)));
    const arms = await outputText();
    await compileAndRun(programFiles("hello"));
    expect(await outputText()).toBe("Tero has 3 users\nexit 0\n");

    await runSource(hello["app/main.tero"], "exit");
    expect(await outputText()).toBe("Tero has 3 users\nexit 0\n");

    await runSource(variant, "exit");
    expect(await outputText()).toBe("42 items for Ada\nexit 0\n");

    for (const error of sourceErrors) {
      await runSource(error.main, error.rule);
      const text = await outputText() ?? "";
      expect(text).toStartWith(`app/main.tero:${error.line}:${error.column}: [${error.rule}] `);
      expect(text.split("\n")).toHaveLength(1);
    }

    await runSource(forever, "spinning");
    expect(await outputText()).toBe("spinning\n");
    await page.getByRole("button", { name: "Stop", exact: true }).click();
    await page.waitForFunction(() => document.querySelector("#output")?.textContent?.includes("stopped"));
    expect(await outputText()).toBe("spinning\nstopped\n");

    const start = async (bytes: Uint8Array) => page.evaluate(async (values) => {
      const path = "/main.ts";
      const app = await import(path) as { start(program: Uint8Array): Promise<void> };
      void app.start(new Uint8Array(values));
    }, [...bytes]);

    const short = clockFixture("short");
    const long = clockFixture("long");
    const beforeWait = performance.now();
    await start(short);
    await page.waitForFunction(() => document.querySelector("#output")?.textContent === "waiting\nawake\nexit 0\n");
    expect(performance.now() - beforeWait).toBeGreaterThanOrEqual(40);
    expect(await outputText()).toBe("waiting\nawake\nexit 0\n");
    await start(long);
    await page.waitForFunction(() => document.querySelector("#output")?.textContent === "waiting\n");
    await page.getByRole("button", { name: "Stop", exact: true }).click();
    await page.waitForFunction(() => document.querySelector("#output")?.textContent?.includes("stopped"));
    expect(await outputText()).toBe("waiting\nstopped\n");

    await start(fixture());
    await page.waitForFunction(() => document.querySelector("#output")?.textContent?.includes("exit 0"));
    expect(await page.locator("#output").textContent()).toBe("Hello, Tero\nexit 0\n");

    await start(fixture("defect"));
    await page.waitForFunction(() => document.querySelector("#output")?.textContent?.includes("defect"));
    expect(await page.locator("#output").textContent()).toContain("defect [host.entry.exit_code] at app/main.tero:4:3");

    await start(fixture("forever"));
    await page.waitForFunction(() => document.querySelector("#output")?.textContent?.includes("Hello, Tero"));
    await page.getByRole("button", { name: "Stop", exact: true }).click();
    await page.waitForFunction(() => document.querySelector("#output")?.textContent?.includes("stopped"));
    expect(await page.getByRole("button", { name: "Stop", exact: true }).isDisabled()).toBe(true);
    expect(errors).toEqual([]);

    await page.setViewportSize({ width: 320, height: 640 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    await page.locator("#source").focus();
    await page.keyboard.press("Tab");
    expect(await page.locator("#run").evaluate((element) => document.activeElement === element)).toBe(true);

    production = await preview({ root, preview: { host: "127.0.0.1", port: 0 }, logLevel: "error" });
    const productionUrl = production.resolvedUrls?.local[0];
    if (!productionUrl) throw new Error("Vite preview did not provide a URL");
    await page.goto(productionUrl);
    await page.getByRole("button", { name: "Run", exact: true }).click();
    await page.waitForFunction(() => document.querySelector("#output")?.textContent?.includes("exit"));
    expect(await page.locator("#output").textContent()).toBe("Tero has 3 users\nexit 0\n");
    const assets = readdirSync(`${root}/dist/assets`);
    const runWorker = assets.find((name) => name.startsWith("run-worker-") && name.endsWith(".js"));
    if (!runWorker) throw new Error("the production run worker was not emitted");
    const productionRun = await page.evaluate(async ({ workerPath, values }) => {
      const worker = new Worker(new URL(workerPath, location.href), { type: "module" });
      const output: string[] = [];
      try {
        return await new Promise<{ output: string[]; end: { kind: string; code?: number } }>((resolve, reject) => {
          worker.onmessage = (event) => {
            if (event.data.type === "output") output.push(event.data.text);
            else resolve({ output, end: event.data.end });
          };
          worker.onerror = (event) => reject(new Error(event.message));
          worker.postMessage({ type: "run", program: new Uint8Array(values), runtime: null, fuel: 1 });
        });
      } finally {
        worker.terminate();
      }
    }, { workerPath: `assets/${runWorker}`, values: [...fixture()] });
    expect(productionRun).toEqual({ output: ["Hello, Tero\n"], end: { kind: "exit", code: 0 } });
    expect(errors).toEqual([]);
    console.log(`Browser: hello compiled from source in ${compileMilliseconds.toFixed(1)} ms`);
    console.log(`Browser: compile times ${JSON.stringify(Object.fromEntries(Object.entries(compileTimes).map(([name, ms]) => [name, Math.round(ms)])))}`);
    console.log(`Browser: a 2 MB source compiled and ran in ${largeMilliseconds} ms; 3000 arms gave: ${arms?.slice(0, 200)}`);
    console.log("Browser: real compiler diagnostics; every program under compiler/programs, ten source errors, stack and memory defects, a 2 MB source, a compile time limit and Stop on a never-ending source program; hand-emitted Hello, Tero + exit 0; positioned defect; infinite tail recursion stopped; keyboard/mobile; production workers and wasm loaded");
  } finally {
    await browser.close();
    await server.close();
    await production?.close();
  }
}, 600_000);
