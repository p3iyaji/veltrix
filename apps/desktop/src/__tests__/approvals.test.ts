// The Approvals queue (UX S-22; E24-02, owner decisions 2026-12-23): gates and configuration
// reviews across projects, the sidebar badge kept current by events, review in place with
// Approve through the core's native confirmation and Reject through a confirm bar.
import { EngineError } from "@veltrix/ipc-client";
import { flushPromises, mount } from "@vue/test-utils";
import axe from "axe-core";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory } from "vue-router";
import { createFakeEngine, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));
const toasts = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
vi.mock("vue-sonner", async (real) => ({ ...(await real<object>()), toast: Object.assign(vi.fn(), toasts) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");

const mounted: { unmount(): void }[] = [];
const P1 = "0190f6a0-0000-7000-8000-0000000000p1";
const P2 = "0190f6a0-0000-7000-8000-0000000000p2";

const hourAgo = () => new Date(Date.now() - 3_600_000).toISOString();
const inHours = (h: number) => new Date(Date.now() + h * 3_600_000).toISOString();

function gate(extra: Record<string, unknown> = {}) {
  return {
    kind: "pipeline_gate",
    project_id: P1,
    project_name: "Shop",
    requested_at: hourAgo(),
    expires_at: inHours(23),
    approval_id: "0190f6a0-0000-7000-8000-00000000ap01",
    run_id: "0190f6a0-0000-7000-8000-000000run007",
    run_number: 7,
    stage_id: "ship",
    stage_name: "Ship it",
    instructions: "Check staging first.",
    self_approval: "allowed_when_solo",
    commit: "0123456789abcdef0123456789abcdef01234567",
    ref: "main",
    config_hash: null,
    runs: [],
    ...extra,
  };
}
const review = {
  kind: "config_review",
  project_id: P2,
  project_name: "Blog",
  requested_at: hourAgo(),
  expires_at: null,
  approval_id: null,
  run_id: null,
  run_number: null,
  stage_id: null,
  stage_name: null,
  instructions: null,
  self_approval: null,
  commit: "abcdef0123456789abcdef0123456789abcdef01",
  ref: "main",
  config_hash: "h1",
  runs: [{ run_id: "r1", number: 1 }, { run_id: "r2", number: 2 }],
};

let items: unknown[];
beforeEach(() => {
  fake = createFakeEngine();
  toasts.error.mockReset();
  items = [gate(), review];
  fake.answers["approval.list"] = () => ({ count: items.length, items: structuredClone(items) });
  fake.answers["pipeline.gate.approve"] = () => {
    items = [review];
    return { approval_id: "a", decision: "approved", decided_at: "t" };
  };
  fake.answers["pipeline.gate.reject"] = () => {
    items = [review];
    return { approval_id: "a", decision: "rejected", decided_at: "t" };
  };
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

async function settled() {
  await flushPromises();
  await vi.dynamicImportSettled();
  await flushPromises();
}

async function open(path: string) {
  const router = createAppRouter(createMemoryHistory());
  await router.push(path);
  await router.isReady();
  const w = mount(App, { global: { plugins: [createPinia(), router] }, attachTo: document.body });
  mounted.push(w);
  await flushPromises();
  fake.connect();
  await settle();
  await settled();
}

const $ = <T extends HTMLElement = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const $$ = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
const text = (sel: string) => $(sel)?.textContent?.replace(/\s+/g, " ").trim();
const click = async (sel: string) => {
  $<HTMLButtonElement>(sel)!.click();
  await settled();
};
const later = async () => {
  await new Promise((r) => setTimeout(r, 350));
  await settled();
};

describe("the Approvals queue", () => {
  it("lists gates and configuration reviews across projects, with a badge in the sidebar", async () => {
    await open("/approvals");
    expect($$("[data-item]").map((i) => i.dataset.item)).toEqual(["pipeline_gate", "config_review"]);
    expect(text("[data-item=pipeline_gate]")).toContain("Approve “Ship it” in run #7");
    expect(text("[data-item=pipeline_gate]")).toContain("Shop · 0123456 · main · waiting since 1 hr. ago");
    expect(text("[data-item=pipeline_gate] [data-expires]")).toBe("expires in 23 hr.");
    expect(text("[data-item=config_review] [data-held]")).toBe("Holds runs #1, #2 until it's reviewed.");
    expect($<HTMLAnchorElement>("[data-item=config_review] [data-action=review-config]")!.getAttribute("href")).toBe(`/projects/${P2}/config-review`);
    // The badge, with its count for screen readers.
    expect(text("[data-destination=approvals] [data-approvals-badge] [aria-hidden]")).toBe("2");
    expect(text("[data-destination=approvals] [data-approvals-badge] .sr-only")).toBe("2 decisions waiting");

    // Review in place: instructions, what it's bound to, a link to the run.
    await click("[data-item=pipeline_gate] [data-action=review]");
    expect(text("[data-instructions]")).toBe("Check staging first.");
    expect($<HTMLAnchorElement>("[data-action=open-run]")!.getAttribute("href")).toBe(`/projects/${P1}/runs/7`);
    const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);

    // Approve: the engine asks the core for the native confirmation; the queue updates.
    await click("[data-action=approve]");
    const approve = fake.calls.find((c) => c.method === "pipeline.gate.approve")!;
    expect(approve.input).toEqual({ run_id: gate().run_id, stage_id: "ship" });
    expect(approve.meta).toMatchObject({ project_id: P1 });
    expect($$("[data-item]").map((i) => i.dataset.item)).toEqual(["config_review"]);
    expect(text("[data-approvals-badge] .sr-only")).toBe("1 decision waiting");
  });

  it("rejects after an inline confirmation, and says when the native dialog was declined", async () => {
    fake.answers["pipeline.gate.approve"] = () => {
      throw new EngineError({ code: -32000, message: "declined", data: { code: "CONFIRM_DECLINED", message: "declined", retryable: false, explanation_id: "confirm.declined" } } as never);
    };
    await open("/approvals");
    await click("[data-action=review]");
    await click("[data-action=approve]");
    expect($$("[data-item]")).toHaveLength(2);
    expect(toasts.error).not.toHaveBeenCalled();

    await click("[data-action=reject]");
    expect(fake.calls.some((c) => c.method === "pipeline.gate.reject")).toBe(false);
    expect($("[data-action=confirm]")).not.toBeNull();
    await click("[data-action=confirm]");
    expect(fake.calls.filter((c) => c.method === "pipeline.gate.reject").map((c) => c.input)).toEqual([{ run_id: gate().run_id, stage_id: "ship" }]);
    expect($$("[data-item]").map((i) => i.dataset.item)).toEqual(["config_review"]);
  });

  it("can't approve a forbidden gate, but can reject it", async () => {
    items = [gate({ self_approval: "forbidden" })];
    await open("/approvals");
    await click("[data-action=review]");
    expect($("[data-forbidden]")).not.toBeNull();
    expect($<HTMLButtonElement>("[data-action=approve]")!.disabled).toBe(true);
    expect($<HTMLButtonElement>("[data-action=reject]")!.disabled).toBe(false);
  });

  it("counts again when an approval or a job changes, and says when nothing is waiting", async () => {
    items = [];
    await open("/");
    expect($("[data-approvals-badge]")).toBeNull();
    items = [gate()];
    fake.emit("engine", "approval", { approval_id: "a", subject_type: "pipeline_gate", state: "pending" });
    await later();
    expect(text("[data-approvals-badge] .sr-only")).toBe("1 decision waiting");
    items = [];
    fake.emit("engine", "job", { job_id: "j", kind: "pipeline.run", state: "waiting_approval" });
    await later();
    expect($("[data-approvals-badge]")).toBeNull();

    for (const w of mounted.splice(0)) w.unmount();
    document.body.innerHTML = "";
    await open("/approvals");
    expect(text("[data-empty]")).toBe("Nothing is waiting for your approval.");
  });
});
