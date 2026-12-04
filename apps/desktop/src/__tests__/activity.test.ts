// Activity (UX S-23; E09-11): every job, and the audit log with filters, verification and
// export.
import { flushPromises, mount } from "@vue/test-utils";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory } from "vue-router";
import { createFakeEngine, job, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));
const toasts = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
vi.mock("vue-sonner", async (real) => ({ ...(await real<object>()), toast: Object.assign(vi.fn(), toasts) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");

const mounted: { unmount(): void }[] = [];
const id = (n: number) => `0190f6a0-0000-7000-8000-0000000000${String(n).padStart(2, "0")}`;

function record(seq: number, action: string, data: Record<string, unknown> = {}) {
  return {
    seq,
    id: id(seq),
    ts: "2026-12-04T09:00:00.000Z",
    actor: "user:local",
    action,
    subject_type: null,
    subject_id: null,
    project_id: null,
    correlation_id: null,
    data,
    prev_hash: "0".repeat(64),
    hash: "1".repeat(64),
  };
}

beforeEach(() => {
  fake = createFakeEngine();
  toasts.success.mockReset();
  toasts.error.mockReset();
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

async function open(path: string) {
  const router = createAppRouter(createMemoryHistory());
  await router.push(path);
  await router.isReady();
  const w = mount(App, { global: { plugins: [createPinia(), router] }, attachTo: document.body });
  mounted.push(w);
  await flushPromises();
  fake.connect();
  await settle();
  await flushPromises();
  await vi.dynamicImportSettled();
  await flushPromises();
  return router;
}

const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
const lastCall = (method: string) => fake.calls.filter((c) => c.method === method).at(-1);
const button = (text: string) => [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === text)!;
function type(sel: string, value: string) {
  const input = $(sel) as HTMLInputElement;
  input.value = value;
  input.dispatchEvent(new Event("input"));
}

describe("the jobs tab", () => {
  it("lists jobs newest first, leaving out pipeline steps, and pages", async () => {
    fake.answers["job.list"] = ((input: { before_job_id?: string }) =>
      input.before_job_id
        ? { jobs: [job(id(3), "succeeded")], next_before_job_id: null }
        : {
            jobs: [job(id(1), "running"), job(id(9), "running", { parent_id: id(1) }), job(id(2), "failed")],
            next_before_job_id: id(2),
          }) as never;
    await open("/activity");
    const rows = () => [...document.querySelectorAll<HTMLElement>("[data-job]")].map((r) => r.dataset.job);
    expect(rows()).toEqual([id(1), id(2)]);
    expect($(`[data-job="${id(2)}"]`)?.textContent).toContain("Failed");
    expect($(`[data-job="${id(1)}"] a`)?.getAttribute("href")).toContain(`/activity/jobs/${id(1)}`);
    button("Load more").click();
    await flushPromises();
    expect(lastCall("job.list")?.input).toMatchObject({ before_job_id: id(2) });
    expect(rows()).toEqual([id(1), id(2), id(3)]);
  });

  it("asks the engine for the states the filter names", async () => {
    await open("/activity");
    expect(lastCall("job.list")?.input).toEqual({ limit: 50 });
    expect(document.body.textContent).toContain("No jobs yet");
  });
});

describe("the audit tab", () => {
  it("keeps the tab in the URL and shows records newest first", async () => {
    fake.answers["audit.list"] = (() => ({
      records: [record(2, "settings.security_changed", { setting: "device_auth", from: true, to: false }), record(1, "audit.export")],
      next_after_seq: null,
      next_before_seq: 1,
    })) as never;
    const router = await open("/activity");
    $("[data-tab=audit]")!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    $("[data-tab=audit]")!.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    $("[data-tab=audit]")!.dispatchEvent(new FocusEvent("focus"));
    await flushPromises();
    expect(router.currentRoute.value.query).toEqual({ tab: "audit" });
    expect(lastCall("audit.list")?.input).toEqual({ order: "desc", limit: 100 });
    const rows = [...document.querySelectorAll<HTMLElement>("[data-seq]")];
    expect(rows.map((r) => r.dataset.seq)).toEqual(["2", "1"]);
    expect(rows[0]!.textContent).toContain('"setting":"device_auth"');
  });

  it("filters in the engine by action, local days and correlation ID", async () => {
    await open("/activity?tab=audit");
    type("[data-filter=action] input, input[data-filter=action]", "settings.");
    type("input[data-filter=from]", "2026-12-01");
    type("input[data-filter=to]", "2026-12-04");
    type("input[data-filter=correlation]", "not-a-uuid");
    await flushPromises();
    expect(button("Apply").disabled).toBe(true);
    expect(document.body.textContent).toContain("A correlation ID looks like");
    type("input[data-filter=correlation]", id(7));
    await flushPromises();
    button("Apply").click();
    await flushPromises();
    expect(lastCall("audit.list")?.input).toEqual({
      order: "desc",
      limit: 100,
      action: "settings.",
      from: new Date(2026, 11, 1).toISOString(),
      to: new Date(2026, 11, 5).toISOString(),
      correlation_id: id(7),
    });
    expect(document.body.textContent).toContain("No records match.");
    button("Clear filters").click();
    await flushPromises();
    expect(lastCall("audit.list")?.input).toEqual({ order: "desc", limit: 100 });
  });

  it("verifies the chain and says where it breaks", async () => {
    await open("/activity?tab=audit");
    $("[data-activity=verify]")!.click();
    await flushPromises();
    expect($("[data-activity=verification]")?.dataset.ok).toBe("true");
    expect($("[data-activity=verification]")?.textContent).toContain("The audit log is intact");

    fake.answers["audit.verify"] = () => ({
      ok: false,
      checked: 5,
      last_good_seq: 3,
      from_checkpoint: null,
      first_broken: { seq: 4, reason: "record_altered" },
    });
    $("[data-activity=verify]")!.click();
    await flushPromises();
    const v = $("[data-activity=verification]")!;
    expect(v.dataset.ok).toBe("false");
    expect(v.textContent).toContain("Record 4: it was edited after it was written.");
    expect(v.textContent).toContain("Records up to 3 are intact.");
  });

  it("exports where the user chooses, and does nothing if they cancel", async () => {
    await open("/activity?tab=audit");
    $("[data-activity=export]")!.click();
    await flushPromises();
    expect(lastCall("export_audit")?.input).toEqual({ fileName: expect.stringMatching(/^veltrix-audit-\d{4}-\d{2}-\d{2}\.jsonl$/) });
    expect(toasts.success).not.toHaveBeenCalled();

    fake.setExportTo("/Users/someone/Desktop/audit.jsonl");
    const lists = fake.calls.filter((c) => c.method === "audit.list").length;
    $("[data-activity=export]")!.click();
    await flushPromises();
    expect(toasts.success).toHaveBeenCalledWith("Exported 3 records to /Users/someone/Desktop/audit.jsonl");
    // The export is audited, so the list is read again.
    expect(fake.calls.filter((c) => c.method === "audit.list").length).toBe(lists + 1);
  });
});
