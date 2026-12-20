// The log viewer (UX §12.2; SR-01; E22-03): safe ANSI rendering, a virtual window over
// 100,000 lines, summary and full, live lines and gaps, search, pausing, and the masked
// download through the core's Save dialog.
import { flushPromises, mount } from "@vue/test-utils";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { parseAnsi, plainText } from "@/components/veltrix/ansi";
import { createFakeEngine, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
const toasts = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
vi.mock("vue-sonner", async (real) => ({ ...(await real<object>()), toast: Object.assign(vi.fn(), toasts) }));

const { default: LogViewer } = await import("@/components/veltrix/LogViewer.vue");

const JOB = "0190f6a0-0000-7000-8000-0000000job01";
type Line = { seq: number; ts: string; stream: string; step: string | null; line: string };
let file: Line[];

const mounted: { unmount(): void }[] = [];
afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

beforeEach(() => {
  fake = createFakeEngine();
  toasts.success.mockReset();
  file = [];
  // Pages of the log file, 10,000 lines at a time.
  fake.answers["logs.read"] = (input: { from_seq: number; limit: number }) => {
    const rest = file.filter((l) => l.seq >= input.from_seq);
    const page = rest.slice(0, input.limit);
    const next = rest[input.limit];
    return { lines: page, next_seq: next ? next.seq : null, truncated: false };
  };
});

function line(seq: number, text: string, stream = "stdout", step: string | null = "tests"): Line {
  return { seq, ts: "2026-12-20T10:00:00.000Z", stream, step, line: text };
}

async function open(props: Record<string, unknown> = {}) {
  const w = mount(LogViewer, { props: { jobId: JOB, fileName: "run-3-tests", ...props }, attachTo: document.body });
  mounted.push(w);
  await flushPromises();
  await flushPromises();
  return w;
}

const $ = <T extends HTMLElement = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const $$ = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
const rows = () => $$("[data-log-line]");
const texts = () => rows().map((r) => r.textContent?.trim());

describe("the ANSI renderer", () => {
  it("turns colour and style codes into styled segments", () => {
    expect(parseAnsi("\u001b[31mred\u001b[0m plain \u001b[1;92mbold green\u001b[22m!")).toEqual([
      { fg: 1, text: "red" },
      { text: " plain " },
      { bold: true, fg: 10, text: "bold green" },
      { fg: 10, text: "!" },
    ]);
    expect(parseAnsi("\u001b[38;5;196mx\u001b[48;2;0;0;255my")).toEqual([{ fg: 9, text: "x" }, { fg: 9, bg: 12, text: "y" }]);
    expect(parseAnsi("\u001b[3;4mi\u001b[23;24mn\u001b[39;49m")).toEqual([{ italic: true, underline: true, text: "i" }, { text: "n" }]);
  });

  it("drops every other escape and control, keeping text as text", () => {
    expect(plainText("\u001b[2J\u001b[1;1H\u001b]0;title\u0007\u001b]8;;https://example.com\u001b\\link\u001b]8;;\u001b\\ done\u0007\u0008")).toBe("link done");
    expect(plainText("a\tb\r")).toBe("a    b");
    expect(plainText("\u009b31mx")).toBe("x");
    expect(plainText("<img src=x onerror=alert(1)>")).toBe("<img src=x onerror=alert(1)>");
  });
});

describe("the log viewer", () => {
  it("renders only the visible window of 100,000 lines, as text", async () => {
    file = Array.from({ length: 100_000 }, (_, i) => line(Math.floor(i / 200) + 1, `line ${i}`, i % 1000 === 0 ? "system" : "stdout"));
    file[99_999] = line(500, "<b>not bold</b> \u001b[31mred\u001b[0m");
    await open({ failed: true });
    // Full (it failed), at the end, with a few dozen rows in the page at most.
    expect($("[data-action=log-full]")!.getAttribute("aria-pressed")).toBe("true");
    expect(rows().length).toBeLessThan(100);
    expect($("[data-log]")!.getAttribute("aria-label")).toBe("Log, 100,000 lines");
    const lastRow = $("[data-log-line='99999']")!;
    expect(lastRow.textContent).toContain("<b>not bold</b> red");
    expect(lastRow.querySelector("b")).toBeNull();
    expect(lastRow.querySelector(".ansi-fg-1")!.textContent).toBe("red");
    // 10 pages read.
    expect(fake.calls.filter((c) => c.method === "logs.read")).toHaveLength(10);
  });

  it("shows VELTRIX's lines and errors in the summary, every line in full", async () => {
    file = [line(1, "tests: started", "system", null), line(1, "PASS a"), line(1, "warning: careful", "stderr"), line(1, "tests: succeeded", "system", null)];
    await open();
    expect(texts()).toEqual(["tests: started", "tests warning: careful", "tests: succeeded"]);
    expect($("[data-log-line='1']")!.dataset.stream).toBe("stderr");
    $<HTMLButtonElement>("[data-action=log-full]")!.click();
    await flushPromises();
    expect(rows()).toHaveLength(4);
    // Mounted alone, outside the page's landmarks: the region rule is the page's concern.
    const r = await axe.run($("[data-log-viewer]")!, { rules: { "color-contrast": { enabled: false }, region: { enabled: false } } });
    expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
  });

  it("follows new lines live, and re-reads after a gap", async () => {
    file = [line(1, "one")];
    await open({ failed: true });
    expect(texts()).toEqual(["tests one"]);
    // Live events come after the file's lines (the fake numbers all events from 1).
    fake.emit("job/other", "log", { lines: [] });
    fake.emit(`job/${JOB}`, "log", { lines: [{ ts: "t", stream: "stdout", step: "tests", line: "two" }] });
    await flushPromises();
    expect(texts()).toEqual(["tests one", "tests two"]);
    // Lines it missed are read from the file.
    file.push(line(10, "ten"), line(11, "eleven"));
    fake.emit(`job/${JOB}`, "log_gap", { from_seq: 10, to_seq: 11 });
    await flushPromises();
    await flushPromises();
    expect(texts()).toEqual(["tests one", "tests two", "tests ten", "tests eleven"]);
  });

  it("searches lines, steps through matches, and pauses following", async () => {
    file = Array.from({ length: 50 }, (_, i) => line(1, i % 10 === 3 ? `error at ${i}` : `ok ${i}`));
    await open({ failed: true });
    const search = $<HTMLInputElement>("[data-log-search]")!;
    search.value = "ERROR";
    search.dispatchEvent(new Event("input"));
    await flushPromises();
    expect($("[data-log-matches]")!.textContent).toBe("1 of 5");
    expect($("[data-current=true]")!.dataset.logLine).toBe("3");
    $<HTMLButtonElement>("[data-action=log-next]")!.click();
    await flushPromises();
    expect($("[data-current=true]")!.dataset.logLine).toBe("13");
    $<HTMLButtonElement>("[data-action=log-previous]")!.click();
    $<HTMLButtonElement>("[data-action=log-previous]")!.click();
    await flushPromises();
    expect($("[data-current=true]")!.dataset.logLine).toBe("43");
    search.value = "nothing";
    search.dispatchEvent(new Event("input"));
    await flushPromises();
    expect($("[data-log-matches]")!.textContent).toBe("No match");
    // Pause and resume.
    const pause = $<HTMLButtonElement>("[data-action=log-pause]")!;
    pause.click();
    await flushPromises();
    expect(pause.textContent?.trim()).toBe("Resume autoscroll");
    pause.click();
    await flushPromises();
    expect(pause.textContent?.trim()).toBe("Pause autoscroll");
  });

  it("downloads through the core's Save dialog, suggesting a plain name", async () => {
    file = [line(1, "x")];
    fake.setExportTo("/Users/me/run-3-tests.log");
    await open();
    $<HTMLButtonElement>("[data-action=log-download]")!.click();
    await flushPromises();
    expect(fake.calls.find((c) => c.method === "export_log")!.input).toEqual({ jobId: JOB, fileName: "run-3-tests.log" });
    expect(toasts.success).toHaveBeenCalledWith("Saved 3 lines to /Users/me/run-3-tests.log.");
    // Cancelled: nothing said.
    fake.setExportTo(undefined);
    toasts.success.mockReset();
    $<HTMLButtonElement>("[data-action=log-download]")!.click();
    await flushPromises();
    expect(toasts.success).not.toHaveBeenCalled();
  });
});
