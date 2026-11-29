// Spike S7 benchmark: drives the built prototype in headless system Chrome (no browser download).
// Usage: pnpm build && node bench/bench.mjs [screenshot-dir]
import { spawn } from "node:child_process";
import { chromium } from "playwright-core";

const shotDir = process.argv[2];
const server = spawn("node_modules/.bin/vite", ["preview", "--host", "127.0.0.1", "--port", "4173", "--strictPort"], { stdio: "ignore" });
await new Promise((r) => setTimeout(r, 2500));
const BASE = "http://127.0.0.1:4173/";
const mod = process.platform === "darwin" ? "Meta" : "Control";

const stats = (xs) => {
  const s = [...xs].sort((a, b) => a - b);
  const q = (p) => s[Math.min(s.length - 1, Math.floor(p * s.length))];
  return s.length ? `median ${q(0.5).toFixed(0)} ms, p95 ${q(0.95).toFixed(0)} ms (n=${s.length})` : "n/a";
};

const browser = await chromium.launch({ channel: "chrome", headless: true });
try {
  for (const throttle of [1, 4]) {
    for (const [label, query] of [["laravel(8)", ""], ["50", "stages=50"], ["200", "stages=200"]]) {
      for (const view of ["graph", "list"]) {
        const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
        const cdp = await page.context().newCDPSession(page);
        await cdp.send("Emulation.setCPUThrottlingRate", { rate: throttle });
        await page.goto(`${BASE}?${query}&view=${view}`);
        await page.waitForFunction(() => window.__metrics.render !== undefined, null, { timeout: 60000 });
        const render = await page.evaluate(() => window.__metrics.render);
        if (shotDir && throttle === 1 && view === "graph" && label !== "200") {
          await page.waitForTimeout(400);
          await page.screenshot({ path: `${shotDir}/s7-graph-${label.replace(/\W/g, "")}.png` });
        }
        await page.focus("#editor");
        const keys = [
          ...Array(8).fill("ArrowRight"), ...Array(4).fill("ArrowDown"), ...Array(4).fill("ArrowUp"),
          ...Array(5).fill("a"), ...Array(3).fill("Delete"), ...Array(3).fill(`${mod}+z`),
          "Enter", "Escape",
        ];
        for (const k of keys) { await page.keyboard.press(k); await page.waitForTimeout(30); }
        await page.waitForTimeout(300);
        const samples = await page.evaluate(() => window.__metrics.samples);
        const by = (ops) => samples.filter((s) => ops.includes(s.op)).map((s) => s.ms);
        console.log(
          `RESULT cpu=${throttle}x stages=${label.padEnd(10)} view=${view.padEnd(5)} render=${render.toFixed(0).padStart(5)} ms | ` +
          `navigate: ${stats(by(["navigate"]))} | edit(add/delete/undo): ${stats(by(["add", "delete", "undo"]))}`,
        );
        await page.close();
      }
    }
  }

  // Same model across views: edit in graph, switch to list, compare.
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  await page.goto(`${BASE}?view=graph`);
  await page.waitForFunction(() => window.__metrics.render !== undefined);
  await page.focus("#editor");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("a");
  const before = await page.evaluate(() => window.__editor.toJSON());
  await page.getByLabel("List").check();
  await page.waitForTimeout(200);
  const after = await page.evaluate(() => window.__editor.toJSON());
  const listed = await page.locator(".list li").count();
  const stagesNow = JSON.parse(after).stages.length;
  console.log(`CHECK same-model graph->list: json_identical=${before === after} list_rows=${listed} stages=${stagesNow}`);
  if (shotDir) await page.screenshot({ path: `${shotDir}/s7-list-laravel.png` });

  // Cycle rejection: make "install" depend on "production" (which already follows install).
  const cyc = await page.evaluate(() => window.__editor.connect("production", "install"));
  console.log(`CHECK cycle rejected: ok=${cyc.ok} reason="${cyc.reason}"`);
  // Undo restores exactly.
  const orig = await page.evaluate(() => { const e = window.__editor; e.undo(); return e.toJSON(); });
  console.log(`CHECK undo restores: stages=${JSON.parse(orig).stages.length}`);
  await page.close();
} finally {
  await browser.close();
  server.kill();
}
