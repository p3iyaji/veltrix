// Project overview (UX S-06, W-3; E11-03, owner decisions 2026-12-09): the header and its mode,
// the next action, the Git summary, and the sections later stories fill in.
import { flushPromises, mount } from "@vue/test-utils";
import axe from "axe-core";
import { createPinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryHistory, type Router } from "vue-router";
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
const MINE = "0190f6a0-0000-7000-8000-00000000ws01";
let router: Router;

beforeEach(() => {
  fake = createFakeEngine();
  toasts.success.mockReset();
  toasts.error.mockReset();
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
  delete document.documentElement.dataset.mode;
});

/** Adds the folder as a project, as project.add would, and returns its ID. */
function project(path: string): string {
  const r = fake.answers["project.add"]!({ path, workspace_id: MINE } as never) as { project: { project_id: string } };
  return r.project.project_id;
}

async function settled() {
  await flushPromises();
  await vi.dynamicImportSettled();
  await flushPromises();
}

async function open(path: string) {
  router = createAppRouter(createMemoryHistory());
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
const text = (sel: string) => $(sel)?.textContent?.replace(/\s+/g, " ").trim();

describe("the overview", () => {
  it("opens from the projects list", async () => {
    const id = project("/work/shop");
    await open("/projects");
    $<HTMLAnchorElement>(`[data-project="${id}"] a`)!.click();
    await settled();
    expect(router.currentRoute.value.params.projectId).toBe(id);
    expect(fake.calls.filter((c) => c.method === "project.get").at(-1)?.meta).toEqual({ project_id: id });
    expect(text("h1")).toBe("shop");
  });

  it("shows the Git summary and says plainly what isn't there yet", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}`);
    expect(text("[data-section=git]")).toContain("main");
    expect(text("[data-section=git]")).toContain("1 ahead, 0 behind");
    expect(text("[data-section=git]")).toContain("Add the checkout");
    expect(text("[data-section=git]")).toContain("a1b2c3d");
    expect(text("[data-git=changes]")).toBe("2 uncommitted changes");
    expect(text("[data-section=stack]")).toBe("Stack not analysed yet");
    expect(text("[data-section=config]")).toContain("No VELTRIX configuration yet");
    expect(text("[data-section=environments]")).toContain("No environments yet");
    expect(text("[data-section=readiness]")).toContain("Nothing to promote yet");
    expect(text("[data-section=runs]")).toContain("No runs yet");
  });

  it("analyses the project, then offers the guided review (E17-01)", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}`);
    const card = $("[data-section=next]")!;
    expect(card.textContent).toContain("Analyse your project");
    card.querySelector("button")!.click();
    await settled();
    expect(fake.methods()).toContain("discovery.run");
    expect(router.currentRoute.value.name).toBe("discovery-review");
    await router.push(`/projects/${id}`);
    await settled();
    expect(text("[data-section=next]")).toContain("Review what we found");
  });

  it("reviews trust as the next action, then moves on", async () => {
    const id = project("/work/hooks");
    await open(`/projects/${id}`);
    expect($("[data-badge=untrusted]")).not.toBeNull();
    const card = $("[data-section=next]")!;
    expect(card.textContent).toContain("Review this repository's Git settings");
    card.querySelector("button")!.click();
    await flushPromises();
    expect($("[data-trust-prompt]")?.textContent).toContain("core.fsmonitor = ./watch.sh");
    $("[data-trust=trust]")!.click();
    await settled();
    expect($("[data-badge=untrusted]")).toBeNull();
    expect(text("[data-section=next]")).toContain("Analyse your project");
  });

  it("handles a repository with no commits, a detached head, and Git being unavailable", async () => {
    const a = project("/work/shop");
    fake.gitSummary[a] = { state: "ready", branch: null, commit: null, changes: 0, upstream: null, ahead: 0, behind: 0 };
    fake.config[a] = { state: "valid", hash: "a".repeat(64), errors: 0, warnings: 0, findings: [], not_checked: [], review: { needed: false, first: false, changes: 0 } };
    await open(`/projects/${a}`);
    expect(text("[data-section=git]")).toContain("No branch (detached)");
    expect(text("[data-section=git]")).toContain("No commits yet");
    expect(text("[data-git=changes]")).toBe("No uncommitted changes");
    expect(text("[data-config=state]")).toBe("Valid");
    expect($("[data-config=findings]")).toBeNull();

    fake.gitSummary[a] = { state: "unavailable", code: "GIT_NOT_INSTALLED", message: "no git" };
    await router.push("/projects");
    await router.push(`/projects/${a}`);
    await settled();
    expect(text("[data-section=git]")).toContain("Git couldn't read this folder");
  });

  it("shows invalid configuration with its errors first, and says runs are blocked", async () => {
    const a = project("/work/shop");
    fake.config[a] = {
      state: "invalid",
      hash: "b".repeat(64),
      errors: 1,
      warnings: 1,
      findings: [
        { file: ".veltrix/pipeline.json", pointer: "/stages/3/network", rule: "P019", severity: "warning", message: "Test stage 'tests' can reach the internet (`network: egress`).", explanation_id: "config.pipeline.network_widened" },
        { file: ".veltrix/pipeline.json", pointer: "/stages/5/environment", rule: "P012", severity: "error", message: "Deployment 'staging' targets environment 'qa', which has no file in `.veltrix/environments/`.", explanation_id: "config.pipeline.environment_missing" },
      ],
      not_checked: [{ rule: "D002", reason: "No catalogue is installed." }],
      review: null,
    };
    await open(`/projects/${a}`);
    expect(text("[data-config=state]")).toBe("Configuration invalid");
    expect(text("[data-section=config]")).toContain("Runs are blocked until this error is fixed in .veltrix/.");
    const items = [...document.querySelectorAll("[data-config=findings] li")];
    expect(items.map((li) => li.getAttribute("data-severity"))).toEqual(["error", "warning"]);
    expect(items[0]?.textContent).toContain(".veltrix/pipeline.json /stages/5/environment");
    expect(items[0]?.textContent).toContain("targets environment 'qa'");
    expect(text("[data-config=not-checked]")).toBe("1 check couldn't run yet, because what they need isn't available.");
  });

  it("shows warnings on valid configuration without blocking", async () => {
    const a = project("/work/shop");
    fake.config[a] = {
      state: "valid",
      hash: "c".repeat(64),
      errors: 0,
      warnings: 2,
      findings: [
        { file: ".veltrix/environments/production.json", pointer: "/policies/tests_not_run", rule: "E013", severity: "warning", message: "This relaxes a production default: `tests_not_run` is `warn`.", explanation_id: "config.environment.production_relaxed" },
        { file: ".veltrix/environments/production.json", pointer: "/policies/require_approval", rule: "E013", severity: "warning", message: "This relaxes a production default: deployments don't need approval.", explanation_id: "config.environment.production_relaxed" },
      ],
      not_checked: [],
      review: { needed: false, first: false, changes: 0 },
    };
    await open(`/projects/${a}`);
    expect(text("[data-config=state]")).toBe("Valid");
    expect(text("[data-section=config]")).toContain("2 warnings: runs aren't blocked.");
    expect(document.querySelectorAll("[data-config=findings] li[data-severity=warning]")).toHaveLength(2);
    expect($("[data-config=not-checked]")).toBeNull();
  });

  it("explains a project that doesn't exist", async () => {
    await open("/projects/0190f6a0-0000-7000-8000-000000000999");
    expect(document.body.textContent).toContain("That project doesn't exist");
    expect($("h1")).toBeNull();
    expect($("[data-section]")).toBeNull();
  });
});

describe("the project's mode (W-3)", () => {
  const checked = () => $("[data-project=mode] [data-state=checked]")?.getAttribute("value");
  it("follows Settings until the project has its own, and can follow again", async () => {
    const id = project("/work/shop");
    fake.projects[id] = { mode: null };
    await open(`/projects/${id}`);
    expect(checked()).toBe("follow");
    expect(document.documentElement.dataset.mode).toBe("guided");

    $("#project-mode-advanced")!.click();
    await flushPromises();
    expect(fake.calls.filter((c) => c.method === "settings.project.set").at(-1)).toMatchObject({
      input: { mode: "advanced" },
      meta: { project_id: id },
    });
    expect(checked()).toBe("advanced");
    expect(document.documentElement.dataset.mode).toBe("advanced");
    // The global mode is untouched.
    expect(fake.settings.mode).toBe("guided");

    $("#project-mode-follow")!.click();
    await flushPromises();
    expect(fake.projects[id]!.mode).toBeNull();
    expect(checked()).toBe("follow");
    expect(document.documentElement.dataset.mode).toBe("guided");
  });
});

it("has no axe violations", async () => {
  const id = project("/work/hooks");
  await open(`/projects/${id}`);
  expect((await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } })).violations.map((v) => v.id)).toEqual([]);
});
