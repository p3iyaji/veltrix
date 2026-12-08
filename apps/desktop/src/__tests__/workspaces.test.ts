// Workspaces (FR-01; E11-01): the top bar's switcher and Manage workspaces.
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
const MINE = "0190f6a0-0000-7000-8000-00000000ws01";

beforeEach(() => {
  fake = createFakeEngine();
  toasts.success.mockReset();
  toasts.error.mockReset();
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
}

const $ = <T extends HTMLElement = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const button = (text: string, within: ParentNode = document) =>
  [...within.querySelectorAll("button")].find((b) => b.textContent?.trim() === text);
const switcher = () => $("[data-shell=workspace]");
const lastSet = () => fake.calls.filter((c) => c.method === "settings.set").at(-1)?.input;

async function openManage() {
  switcher()!.click();
  await flushPromises();
  $("[data-workspace=manage]")!.click();
  await flushPromises();
  return document.querySelector<HTMLElement>("[role=dialog]")!;
}

async function create(name: string) {
  const input = $<HTMLInputElement>("input[data-workspace=new-name]")!;
  input.value = name;
  input.dispatchEvent(new Event("input"));
  await flushPromises();
  button("Create")!.click();
  await flushPromises();
}

describe("the switcher", () => {
  it("shows the default workspace and switches to another, remembering it", async () => {
    fake.workspaces.push({ workspace_id: "0190f6a0-0000-7000-8000-0000000000aa", name: "Clients", created_at: "t", archived_at: null, active_projects: 2 });
    await open();
    expect(switcher()?.textContent?.trim()).toBe("My workspace");
    switcher()!.click();
    await flushPromises();
    expect($(`[data-workspace="${MINE}"]`)?.getAttribute("aria-current")).toBe("true");
    $("[data-workspace='0190f6a0-0000-7000-8000-0000000000aa']")!.click();
    await flushPromises();
    expect(lastSet()).toEqual({ values: { current_workspace: "0190f6a0-0000-7000-8000-0000000000aa" } });
    expect(switcher()?.textContent?.trim()).toBe("Clients");
  });

  it("falls back to the first active workspace when the setting names an archived one", async () => {
    fake.workspaces.push({ workspace_id: "0190f6a0-0000-7000-8000-0000000000bb", name: "Old", created_at: "t", archived_at: "t", active_projects: 0 });
    fake.settings.current_workspace = "0190f6a0-0000-7000-8000-0000000000bb";
    await open();
    expect(switcher()?.textContent?.trim()).toBe("My workspace");
  });
});

describe("Manage workspaces", () => {
  it("creates a workspace and makes it current", async () => {
    await open();
    const dialog = await openManage();
    expect(dialog.textContent).toContain("My workspace");
    await create("  Client work ");
    expect(fake.calls.find((c) => c.method === "workspace.create")?.input).toEqual({ name: "  Client work " });
    expect(toasts.success).toHaveBeenCalledWith('Workspace "Client work" created');
    expect(switcher()?.textContent?.trim()).toBe("Client work");
  });

  it("explains a name that's taken", async () => {
    await open();
    await openManage();
    await create("my WORKSPACE");
    expect(toasts.error).toHaveBeenCalledWith("The workspace couldn't be created", {
      description: "A workspace already has that name. Workspace names must differ, so the switcher is never ambiguous. Choose another name.",
    });
  });

  it("renames a workspace", async () => {
    await open();
    const dialog = await openManage();
    button("Rename", dialog)!.click();
    await flushPromises();
    const input = dialog.querySelector<HTMLInputElement>("input[aria-label^='New name for']")!;
    input.value = "Personal";
    input.dispatchEvent(new Event("input"));
    await flushPromises();
    button("Save", dialog)!.click();
    await flushPromises();
    expect(fake.calls.find((c) => c.method === "workspace.rename")?.input).toEqual({ workspace_id: MINE, name: "Personal" });
    expect(switcher()?.textContent?.trim()).toBe("Personal");
  });

  it("won't archive the last workspace or one with projects, and says why", async () => {
    fake.workspaces.push({ workspace_id: "0190f6a0-0000-7000-8000-0000000000aa", name: "Clients", created_at: "t", archived_at: null, active_projects: 2 });
    await open();
    const dialog = await openManage();
    const clients = dialog.querySelector<HTMLElement>("[data-row='0190f6a0-0000-7000-8000-0000000000aa']")!;
    expect(clients.querySelector<HTMLButtonElement>("[data-action=archive]")!.disabled).toBe(true);
    expect(clients.textContent).toContain("Archive or move its 2 projects first");
  });

  it("archives after asking, and restores", async () => {
    fake.workspaces.push({ workspace_id: "0190f6a0-0000-7000-8000-0000000000aa", name: "Clients", created_at: "t", archived_at: null, active_projects: 0 });
    await open();
    const dialog = await openManage();
    const row = () => dialog.querySelector<HTMLElement>("[data-row='0190f6a0-0000-7000-8000-0000000000aa']")!;
    row().querySelector<HTMLButtonElement>("[data-action=archive]")!.click();
    await flushPromises();
    expect(row().textContent).toContain('Archive "Clients"?');
    const confirm = [...row().querySelectorAll<HTMLButtonElement>("[data-action=confirm]")][0]!;
    confirm.click();
    await flushPromises();
    expect(fake.calls.find((c) => c.method === "workspace.archive")?.input).toEqual({ workspace_id: "0190f6a0-0000-7000-8000-0000000000aa" });
    expect(dialog.textContent).toContain("Archived");
    // The only active workspace left can't be archived.
    const mine = dialog.querySelector<HTMLElement>(`[data-row='${MINE}']`)!;
    expect(mine.querySelector<HTMLButtonElement>("[data-action=archive]")!.disabled).toBe(true);
    expect(mine.textContent).toContain("Your only active workspace can't be archived.");
    row().querySelector<HTMLButtonElement>("[data-action=restore]")!.click();
    await flushPromises();
    expect(fake.calls.find((c) => c.method === "workspace.restore")?.input).toEqual({ workspace_id: "0190f6a0-0000-7000-8000-0000000000aa" });
    expect(toasts.success).toHaveBeenLastCalledWith('Workspace "Clients" restored');
  });

  it("has no axe violations", async () => {
    fake.workspaces.push({ workspace_id: "0190f6a0-0000-7000-8000-0000000000aa", name: "Old", created_at: "t", archived_at: "t", active_projects: 0 });
    await open();
    const dialog = await openManage();
    const result = await axe.run(dialog, { rules: { "color-contrast": { enabled: false } } });
    expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(" | ")}`)).toEqual([]);
  });
});
