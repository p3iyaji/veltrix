// Configuration review (UX S-25, F-15; E13-06, owner decisions 2026-12-09): the sensitive
// changes since the last approval, and approving them through the core's native dialog.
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

const HASH = "d".repeat(64);
const changes = [
  { kind: "egress_with_secrets", file: ".veltrix/pipeline.json", pointer: "/stages/3", message: "Stage 'tests' receives secrets and can now reach the internet." },
  { kind: "environment_target", file: ".veltrix/environments/production.json", pointer: "/target", message: "Environment 'production' now deploys to target 'other-vps' (before: 'prod-vps')." },
] as const;

function needsReview(id: string, first = false) {
  fake.config[id] = {
    state: "valid", hash: HASH, errors: 0, warnings: 0, findings: [], not_checked: [],
    review: { needed: true, first, changes: changes.length },
  };
  fake.reviews[id] = { config_hash: HASH, approved_hash: first ? null : "e".repeat(64), first, changes: [...changes] };
}

describe("the configuration review", () => {
  it("is offered from the project page when changes affect secrets", async () => {
    const id = project("/work/shop");
    needsReview(id);
    await open(`/projects/${id}`);
    expect(text("[data-config=review]")).toContain("2 changes affect where secrets go. Runs wait until you approve.");
    $<HTMLAnchorElement>("[data-config=review] a")!.click();
    await settled();
    expect(router.currentRoute.value.name).toBe("config-review");
    expect(text("h1")).toBe("Review configuration changes");
  });

  it("lists each change with where it is and why it matters, then approves it", async () => {
    const id = project("/work/shop");
    needsReview(id);
    await open(`/projects/${id}/config-review`);
    const items = [...document.querySelectorAll("[data-review=changes] li")];
    expect(items.map((li) => li.getAttribute("data-kind"))).toEqual(["egress_with_secrets", "environment_target"]);
    expect(items[0]?.textContent).toContain("Stage 'tests' receives secrets and can now reach the internet.");
    expect(items[0]?.textContent).toContain(".veltrix/pipeline.json /stages/3");
    expect(items[0]?.textContent).toContain("could send its secrets outside your computer");
    $<HTMLButtonElement>("[data-review=approve]")!.click();
    await settled();
    expect(fake.calls.filter((c) => c.method === "project.config.approve").at(-1)).toMatchObject({
      input: { config_hash: HASH },
      meta: { project_id: id },
    });
    expect(toasts.success).toHaveBeenCalledWith("Configuration approved");
    expect(router.currentRoute.value.name).toBe("project");
    expect($("[data-config=review]")).toBeNull();
  });

  it("stays when the native dialog is cancelled", async () => {
    const id = project("/work/shop");
    needsReview(id);
    fake.setApprovalConfirmed(false);
    await open(`/projects/${id}/config-review`);
    $<HTMLButtonElement>("[data-review=approve]")!.click();
    await settled();
    expect(toasts.error).not.toHaveBeenCalled();
    expect(router.currentRoute.value.name).toBe("config-review");
    expect($("[data-review=changes]")).not.toBeNull();
  });

  it("explains a first review, and says when there's nothing to review", async () => {
    const id = project("/work/shop");
    needsReview(id, true);
    await open(`/projects/${id}`);
    expect(text("[data-config=review]")).toContain("Review where this configuration sends secrets before its first run.");
    await router.push(`/projects/${id}/config-review`);
    await settled();
    expect(text("h1")).toBe("Review this project's configuration");
    expect(document.body.textContent).toContain("This is the project's first review.");

    fake.reviews[id] = { config_hash: HASH, approved_hash: HASH, first: false, changes: [] };
    await router.push(`/projects/${id}`);
    await router.push(`/projects/${id}/config-review`);
    await settled();
    expect(text("[data-review=none]")).toContain("Nothing to review");
    expect($("[data-review=approve]")).toBeNull();
  });

  it("explains configuration it can't review", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/config-review`);
    expect(document.body.textContent).toContain("A configuration file isn't valid");
    expect($("[data-review=approve]")).toBeNull();
  });
});

it("has no axe violations", async () => {
  const id = project("/work/shop");
  needsReview(id);
  await open(`/projects/${id}/config-review`);
  expect((await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } })).violations.map((v) => v.id)).toEqual([]);
});
