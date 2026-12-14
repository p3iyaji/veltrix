// Project settings (UX S-17; E11-04, owner decisions 2026-12-09): rename, move, archive and
// restore, the sections that come later, and archived projects in the list.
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
const OTHER = "0190f6a0-0000-7000-8000-0000000000aa";
let router: Router;

beforeEach(() => {
  fake = createFakeEngine();
  fake.workspaces.push({ workspace_id: OTHER, name: "Clients", created_at: "t", archived_at: null, active_projects: 0 });
  toasts.success.mockReset();
  toasts.error.mockReset();
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
});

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
const button = (label: string) => [...document.querySelectorAll("button")].find((b) => b.textContent?.trim() === label);
const lastCall = (method: string) => fake.calls.filter((c) => c.method === method).at(-1);

describe("the settings tab", () => {
  it("opens from the overview and shares its header", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}`);
    $("[data-tab=project-settings]")!.click();
    await settled();
    expect(router.currentRoute.value.name).toBe("project-settings");
    expect($("[data-tab=project-settings]")?.getAttribute("aria-current")).toBe("page");
    expect($("h1")?.textContent?.trim()).toBe("shop");
    expect($("[data-section=generated]")?.textContent).toContain("They come with your project's analysis");
    expect($("[data-section=triggers]")?.textContent).toContain("come with pipelines");
  });

  it("renames the project, keeping its slug", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/settings`);
    const input = $<HTMLInputElement>("[data-settings=name]")!;
    expect(button("Rename")?.disabled).toBe(true);
    input.value = "  Store ";
    input.dispatchEvent(new Event("input"));
    await flushPromises();
    button("Rename")!.click();
    await settled();
    expect(lastCall("project.rename")).toEqual({ method: "project.rename", input: { name: "  Store " }, meta: { project_id: id } });
    expect($("h1")?.textContent?.trim()).toBe("Store");
    expect(fake.projectList[0]!.slug).toBe("shop");
    expect(toasts.success).toHaveBeenCalledWith("Project renamed");
  });

  it("moves the project to another workspace", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/settings`);
    expect($<HTMLButtonElement>("[data-action=move]")!.disabled).toBe(true);
    $(`#settings-ws-${OTHER}`)!.click();
    await flushPromises();
    $("[data-action=move]")!.click();
    await settled();
    expect(lastCall("project.move")?.input).toEqual({ workspace_id: OTHER });
    expect(fake.workspaces.map((w) => w.active_projects)).toEqual([0, 1]);
    expect(toasts.success).toHaveBeenCalledWith('Project moved to "Clients"');
  });

  it("archives after asking, then restores", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/settings`);
    $("[data-action=archive]")!.click();
    await flushPromises();
    expect(lastCall("project.archive")).toBeUndefined();
    expect(document.body.textContent).toContain('Archive "shop"?');
    $("[data-action=confirm]")!.click();
    await settled();
    expect(lastCall("project.archive")?.meta).toEqual({ project_id: id });
    expect(document.body.textContent).toContain("This project is archived");
    expect($<HTMLInputElement>("[data-settings=name]")!.disabled).toBe(true);
    expect(fake.workspaces[0]!.active_projects).toBe(0);

    $("[data-action=restore]")!.click();
    await settled();
    expect(fake.projectList[0]!.status).toBe("active");
    expect($("[data-action=archive]")).not.toBeNull();
  });

  it("clears the caches after asking (E18-03)", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/settings`);
    expect($("[data-section=caches]")!.textContent).toContain("Clear caches");
    $("[data-action=clear-caches]")!.click();
    await flushPromises();
    expect(fake.cachesCleared[id]).toBeUndefined();
    expect(document.body.textContent).toContain("Remove this project's package caches");
    $("[data-section=caches] [data-action=confirm]")!.click();
    await settled();
    expect(fake.cachesCleared[id]).toBe(1);
    expect(lastCall("project.caches.clear")?.meta).toEqual({ project_id: id });
    expect(toasts.success).toHaveBeenCalledWith("Caches cleared: 2 cache(s) and 1 job image(s) removed");
    expect($("[data-action=clear-caches]")).not.toBeNull();
  });

  it("explains caches in use", async () => {
    const id = project("/work/shop");
    fake.cacheClearFails[id] = "CACHE_IN_USE";
    await open(`/projects/${id}/settings`);
    $("[data-action=clear-caches]")!.click();
    await flushPromises();
    $("[data-section=caches] [data-action=confirm]")!.click();
    await settled();
    const [title, { description }] = toasts.error.mock.calls[0]! as [string, { description: string }];
    expect(title).toBe("The caches couldn't be cleared");
    expect(description).toContain("A run of this project is using its package caches");
  });

  it("explains a restore refused because the workspace is archived", async () => {
    const id = project("/work/shop");
    fake.answers["project.archive"]!({} as never, { project_id: id });
    fake.workspaces[0]!.archived_at = "t";
    fake.workspaces[1]!.archived_at = null;
    await open(`/projects/${id}/settings`);
    $("[data-action=restore]")!.click();
    await settled();
    const [title, { description }] = toasts.error.mock.calls[0]! as [string, { description: string }];
    expect(title).toBe("The project couldn't be restored");
    expect(description).toContain("Restore the workspace first");
  });

  it("has no axe violations", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/settings`);
    $("[data-action=archive]")!.click();
    await flushPromises();
    expect((await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } })).violations.map((v) => v.id)).toEqual([]);
  });
});

describe("archived projects in the list", () => {
  it("are hidden until asked for, and can be restored there", async () => {
    const id = project("/work/shop");
    project("/work/mono/apps/web");
    fake.answers["project.archive"]!({} as never, { project_id: id });
    await open("/projects");
    const rows = () => [...document.querySelectorAll("[data-project]")].map((r) => r.getAttribute("data-project"));
    expect(rows()).toHaveLength(1);
    $("[data-projects=show-archived]")!.click();
    await settled();
    expect(lastCall("project.list")?.input).toEqual({ workspace_id: MINE, include_archived: true });
    expect(rows()).toHaveLength(2);
    expect($(`[data-project="${id}"] [data-badge=archived]`)).not.toBeNull();
    $(`[data-project="${id}"] [data-action=restore]`)!.click();
    await settled();
    expect(fake.projectList.find((p) => p.project_id === id)!.status).toBe("active");
    expect($(`[data-project="${id}"] [data-badge=archived]`)).toBeNull();
  });
});
