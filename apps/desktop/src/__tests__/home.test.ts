// Home (UX S-02, W-1; E09-09): what needs the user now, running jobs, recent deployments and
// the next action, from today's sources.
import { flushPromises, mount } from "@vue/test-utils";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory } from "vue-router";
import { createFakeEngine, job, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");

const FAILED = "0190f6a0-0000-7000-8000-0000000000c1";
const OLD = "0190f6a0-0000-7000-8000-0000000000c2";
const RUNNING = "0190f6a0-0000-7000-8000-0000000000c3";
const STOPPED = "0190f6a0-0000-7000-8000-0000000000c4";
const LIVE = "0190f6a0-0000-7000-8000-0000000000c5";

const mounted: { unmount(): void }[] = [];
let lists: Record<string, ReturnType<typeof job>[]>;

beforeEach(() => {
  localStorage.clear();
  fake = createFakeEngine();
  lists = { active: [], failed: [], interrupted: [] };
  fake.answers["job.list"] = ((input: { states: string[] }) => {
    const s = input.states;
    const jobs = s.includes("failed") ? lists.failed : s.includes("interrupted") ? lists.interrupted : lists.active;
    return { jobs, next_before_job_id: null };
  }) as never;
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

async function open() {
  const router = createAppRouter(createMemoryHistory());
  await router.push("/");
  await router.isReady();
  const w = mount(App, { global: { plugins: [createPinia(), router] }, attachTo: document.body });
  mounted.push(w);
  await flushPromises();
  fake.connect();
  await settle();
  await flushPromises();
  return router;
}

const $ = (sel: string) => document.querySelector<HTMLElement>(sel);
const attention = () => [...document.querySelectorAll<HTMLElement>("[data-attention]")].map((e) => e.dataset.attention);
const button = (within: HTMLElement | null, text: string) =>
  [...(within?.querySelectorAll("button") ?? [])].find((b) => b.textContent?.trim() === text);

describe("Home", () => {
  it("starts with the next action and says when nothing needs the user", async () => {
    const router = await open();
    expect($("h1")?.textContent?.trim()).toBe("Home");
    expect(document.body.textContent).toContain("Add your first project");
    expect($("[data-home=attention]")?.textContent).toContain("Nothing needs your attention.");
    expect($("[data-home=running]")?.textContent).toContain("Nothing is running.");
    expect($("[data-home=deployments]")?.textContent).toContain("Your deployments will appear here");
    button(document.body, "Go to Projects")!.click();
    await flushPromises();
    // The Projects screen is loaded when first opened.
    await vi.dynamicImportSettled();
    await flushPromises();
    expect(router.currentRoute.value.name).toBe("projects");
  });

  it("lists failures from the last 24 hours until they're dismissed, on this computer", async () => {
    const recent = new Date(Date.now() - 60 * 60 * 1000).toISOString();
    const old = new Date(Date.now() - 25 * 60 * 60 * 1000).toISOString();
    lists.failed = [
      job(FAILED, "failed", { finished_at: recent }),
      job(OLD, "timed_out", { finished_at: old }),
      job("0190f6a0-0000-7000-8000-0000000000c9", "failed", { finished_at: recent, parent_id: FAILED }),
    ];
    let router = await open();
    expect(attention()).toEqual([`failed:${FAILED}`]);
    const item = $(`[data-attention="failed:${FAILED}"]`);
    expect(item?.textContent).toContain("test.build failed");
    button(item, "Open")!.click();
    await flushPromises();
    await vi.dynamicImportSettled();
    await flushPromises();
    expect(router.currentRoute.value.fullPath).toBe(`/activity/jobs/${FAILED}`);

    await router.push("/");
    await flushPromises();
    $(`[data-attention="failed:${FAILED}"] button[aria-label^="Dismiss"]`)!.click();
    await flushPromises();
    expect(attention()).toEqual([]);

    // Remembered after a restart of the app.
    for (const w of mounted.splice(0)) w.unmount();
    router = await open();
    expect(attention()).toEqual([]);
  });

  it("adds a job that fails while Home is open", async () => {
    await open();
    fake.emit("engine", "job", { job_id: LIVE, kind: "test.build", state: "timed_out", from: "running", project_id: null, parent_id: null });
    await flushPromises();
    expect(attention()).toEqual([`failed:${LIVE}`]);
    expect($(`[data-attention="failed:${LIVE}"]`)?.textContent).toContain("test.build ran out of time");
  });

  it("keeps interrupted jobs until they're resumed, without a way to dismiss them", async () => {
    lists.interrupted = [job(STOPPED, "interrupted")];
    fake.answers["job.resume"] = () => ({ state: "queued" });
    await open();
    const item = $(`[data-attention="interrupted:${STOPPED}"]`)!;
    expect(item.querySelector('button[aria-label^="Dismiss"]')).toBeNull();
    button(item, "Resume")!.click();
    await flushPromises();
    expect(fake.calls.find((c) => c.method === "job.resume")?.input).toEqual({ job_id: STOPPED });
    expect(attention()).toEqual([]);
  });

  it("shows checks that haven't passed, with the way to fix them", async () => {
    fake.answers["engine.status"] = () => ({
      state: "ready",
      active_jobs: 0,
      engine_version: "0.1.0",
      protocol: "1.0",
      log_level: "info",
      vault: { state: "ready" },
      git: { state: "unavailable", code: "GIT_NOT_INSTALLED", guidance: ["homebrew"] },
      runtime: { state: "ready", product: "Docker Desktop", version: "4.50.0" },
    });
    const router = await open();
    expect(attention()).toEqual(["check:git:failed"]);
    expect($('[data-attention="check:git:failed"]')?.textContent).toContain("Git isn't installed");
    button($('[data-attention="check:git:failed"]'), "Fix in Settings")!.click();
    await flushPromises();
    await vi.dynamicImportSettled();
    await flushPromises();
    expect(router.currentRoute.value.fullPath).toBe("/settings/git");
  });

  it("puts the engine first when it isn't running", async () => {
    const restart = vi.spyOn(fake.engine, "restartEngine");
    await open();
    fake.setStatus({ state: "stopped" });
    await flushPromises();
    expect(attention()[0]).toBe("engine");
    button($('[data-attention="engine"]'), "Restart")!.click();
    await flushPromises();
    expect(restart).toHaveBeenCalled();
  });

  it("shows running jobs with their progress", async () => {
    lists.active = [job(RUNNING, "running")];
    await open();
    const running = $("[data-home=running]")!;
    expect(running.textContent).toContain("test.build");
    fake.emit(`job/${RUNNING}`, "progress", { percent: 72, message: "Transferring release" });
    await flushPromises();
    expect(running.querySelector("[role=progressbar]")?.getAttribute("aria-valuenow")).toBe("72");
  });
});
