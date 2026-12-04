import { flushPromises, mount } from "@vue/test-utils";
import axe from "axe-core";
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

const JOB = "0190f6a0-0000-7000-8000-000000000001";
const mounted: { unmount(): void }[] = [];

async function mountApp(path = "/") {
  const router = createAppRouter(createMemoryHistory());
  await router.push(path);
  await router.isReady();
  const w = mount(App, { global: { plugins: [createPinia(), router] }, attachTo: document.body });
  mounted.push(w);
  await flushPromises();
  fake.connect();
  await settle();
  await flushPromises();
  return { w, router };
}

const body = () => document.body;
const button = (shell: string) => body().querySelector<HTMLButtonElement>(`[data-shell="${shell}"]`)!;

beforeEach(() => {
  fake = createFakeEngine();
  localStorage.clear();
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

describe("the app shell", () => {
  it("links every destination and marks the current one", async () => {
    const { w, router } = await mountApp("/servers");
    const links = w.findAll("nav[aria-label=Main] a");
    expect(links.map((a) => a.text())).toEqual(["Home", "Projects", "Servers", "Approvals", "Activity", "Settings"]);
    expect(w.find("[data-destination=servers]").attributes("aria-current")).toBe("page");
    expect(w.find("main h1").text()).toBe("Servers");
    expect(document.title).toBe("Servers · VELTRIX");

    await w.find("[data-destination=activity]").trigger("click");
    await flushPromises();
    await vi.dynamicImportSettled();
    await flushPromises();
    expect(router.currentRoute.value.name).toBe("activity");
  });

  it("collapses the sidebar to icons and remembers it", async () => {
    const { w } = await mountApp();
    await w.find("button[aria-label='Collapse the sidebar']").trigger("click");
    expect(w.find("[data-destination=home] span").classes()).toContain("sr-only");
    expect(localStorage.getItem("veltrix.sidebar.collapsed")).toBe("true");
  });

  it("opens the command palette with Ctrl+K and goes where it is told", async () => {
    const { router } = await mountApp();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", ctrlKey: true }));
    await flushPromises();
    const dialog = body().querySelector("[role=dialog]")!;
    expect(dialog.textContent).toContain("Go to");
    const settings = [...dialog.querySelectorAll("[role=option]")].find((o) => o.textContent?.trim() === "Settings")!;
    (settings as HTMLElement).click();
    await flushPromises();
    // Settings loads its view lazily (E09-06).
    await vi.dynamicImportSettled();
    await flushPromises();
    expect(router.currentRoute.value.name).toBe("settings");
  });

  it("shows running jobs and opens the drawer", async () => {
    fake.answers["job.list"] = (input: { states: string[] }) => ({
      jobs: input.states.includes("running") ? [job(JOB, "running")] : [],
      next_before_job_id: null,
    });
    await mountApp();
    expect(button("jobs").getAttribute("aria-label")).toBe("Jobs: 1 running");
    button("jobs").click();
    await flushPromises();
    const drawer = body().querySelector("[role=dialog]")!;
    expect(drawer.textContent).toContain("test.build");
    expect(drawer.textContent).toContain("Running");

    fake.emit("engine", "job", { job_id: JOB, kind: "test.build", state: "succeeded", from: "running", project_id: null, parent_id: null });
    await flushPromises();
    expect(button("jobs").getAttribute("aria-label")).toBe("Jobs: none running");
    expect(button("notifications").getAttribute("aria-label")).toBe("Notifications: 1 unread");
  });

  it("offers to resume an interrupted job from the notification centre", async () => {
    fake.answers["job.list"] = (input: { states: string[] }) => ({
      jobs: input.states.includes("interrupted") ? [job(JOB, "interrupted")] : [],
      next_before_job_id: null,
    });
    fake.answers["job.resume"] = () => ({ state: "queued" });
    await mountApp();
    button("notifications").click();
    await flushPromises();
    const panel = body().querySelector("[role=dialog]")!;
    expect(panel.textContent).toContain("test.build was interrupted");
    const resume = [...panel.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Resume")!;
    resume.click();
    await flushPromises();
    expect(fake.methods()).toContain("job.resume");
    expect(panel.textContent).not.toContain("was interrupted");
  });

  it("shows the engine level, and offers Restart when it is down", async () => {
    const restart = vi.spyOn(fake.engine, "restartEngine");
    await mountApp();
    expect(button("engine").dataset.level).toBe("ready");
    expect(button("engine").textContent).toContain("Engine ready");

    fake.setStatus({ state: "stopped" });
    await flushPromises();
    expect(button("engine").dataset.level).toBe("down");
    button("engine").click();
    await flushPromises();
    const panel = body().querySelector("[role=dialog]")!;
    const restartButton = [...panel.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Restart")!;
    restartButton.click();
    await flushPromises();
    expect(restart).toHaveBeenCalled();
  });

  it("has no axe violations", async () => {
    fake.answers["job.list"] = (input: { states: string[] }) => ({
      jobs: input.states.includes("running") ? [job(JOB, "running")] : [],
      next_before_job_id: null,
    });
    await mountApp("/projects");
    const result = await axe.run(body(), { rules: { "color-contrast": { enabled: false } } });
    expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(" | ")}`)).toEqual([]);
  });
});
