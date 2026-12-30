// Projects (FR-01, UX S-03/S-04; E11-02): the list, and adding a project from a folder, with
// Initialise Git and trust on add (owner decisions 2026-12-09).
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
const OTHER = "0190f6a0-0000-7000-8000-0000000000aa";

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
  await router.push("/projects");
  await router.isReady();
  const w = mount(App, { global: { plugins: [createPinia(), router] }, attachTo: document.body });
  mounted.push(w);
  await flushPromises();
  fake.connect();
  await settle();
  await flushPromises();
  await vi.dynamicImportSettled();
  await flushPromises();
}

const $ = <T extends HTMLElement = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const names = () => [...document.querySelectorAll("[data-project] [data-user-text]")].map((n) => n.textContent?.trim());
const calls = (method: string) => fake.calls.filter((c) => c.method === method).map((c) => c.input);

async function addFolder(path: string | null) {
  fake.setPickTo(path);
  $("[data-action=add-project]")!.click();
  await flushPromises();
}

describe("the projects list", () => {
  it("says there are none yet, then shows a project with placeholders until discovery", async () => {
    await open();
    expect($("[data-empty]")).not.toBeNull();
    await addFolder("/work/shop");
    expect(calls("project.add")).toEqual([{ path: "/work/shop", workspace_id: MINE }]);
    expect(toasts.success).toHaveBeenCalledWith('Project "shop" added');
    expect(names()).toEqual(["shop"]);
    expect($("[data-stack]")?.textContent?.trim()).toBe("Not analysed yet");
    expect($("[data-environments]")?.textContent?.trim()).toBe("None yet");
    expect($("[data-badge=untrusted]")).toBeNull();
    // The workspace now counts it.
    expect(fake.workspaces[0]!.active_projects).toBe(1);
    // No trust question for a repository whose settings run nothing.
    expect($("[data-trust-prompt]")).toBeNull();
  });

  it("shows the current workspace's projects and follows a switch", async () => {
    fake.workspaces.push({ workspace_id: OTHER, name: "Clients", created_at: "t", archived_at: null, active_projects: 0 });
    await open();
    await addFolder("/work/shop");
    expect(names()).toEqual(["shop"]);
    fake.settings.current_workspace = OTHER;
    $("[data-shell=workspace]")!.click();
    await flushPromises();
    $(`[data-workspace="${OTHER}"]`)!.click();
    await flushPromises();
    expect(calls("project.list").at(-1)).toEqual({ workspace_id: OTHER });
    expect(names()).toEqual([]);
  });

  it("does nothing when the folder picker is cancelled", async () => {
    await open();
    await addFolder(null);
    expect(calls("pick_folder")).toHaveLength(1);
    expect(calls("project.add")).toEqual([]);
  });

  it("adds a folder inside a repository", async () => {
    await open();
    await addFolder("/work/mono/apps/web");
    expect(names()).toEqual(["web"]);
    expect(fake.projectList[0]).toMatchObject({ repository: "/work/mono", root: "apps/web" });
  });

  it("explains a folder that is already a project", async () => {
    await open();
    await addFolder("/work/shop");
    await addFolder("/work/shop");
    expect(toasts.error).toHaveBeenCalledTimes(1);
    const [title, { description }] = toasts.error.mock.calls[0]! as [string, { description: string }];
    expect(title).toBe("The project couldn't be added");
    expect(description).toContain("That folder is already a project");
    expect(names()).toEqual(["shop"]);
  });
});

describe("a folder that isn't a Git repository", () => {
  it("offers to initialise Git, then adds it", async () => {
    await open();
    await addFolder("/work/notes");
    const dialog = $("[data-not-in-repo]");
    expect(dialog?.textContent).toContain("/work/notes");
    expect(names()).toEqual([]);
    $("[data-action=init-git]")!.click();
    await flushPromises();
    expect(calls("project.add").at(-1)).toEqual({ path: "/work/notes", workspace_id: MINE, init_git: true });
    expect($("[data-not-in-repo]")).toBeNull();
    expect(names()).toEqual(["notes"]);
  });

  it("adds nothing when the user cancels", async () => {
    await open();
    await addFolder("/work/notes");
    [...$("[data-not-in-repo]")!.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Cancel")!.click();
    await flushPromises();
    expect($("[data-not-in-repo]")).toBeNull();
    expect(calls("project.add")).toHaveLength(1);
    expect(fake.projectList).toEqual([]);
  });
});

describe("trust on add", () => {
  it("lists the settings that can run programs and trusts them when confirmed", async () => {
    await open();
    await addFolder("/work/hooks");
    const prompt = $("[data-trust-prompt]");
    expect(prompt?.textContent).toContain("core.fsmonitor = ./watch.sh");
    expect(prompt?.textContent).toContain("/work/hooks");
    // Until decided, it's added with reduced trust.
    expect($("[data-badge=untrusted]")).not.toBeNull();
    expect((await axe.run(prompt!)).violations.map((v) => v.id)).toEqual([]);
    $("[data-trust=trust]")!.click();
    await flushPromises();
    expect(calls("repository.trust")).toEqual([{ path: "/work/hooks", config_hash: "a".repeat(64), decision: "trust" }]);
    expect($("[data-trust-prompt]")).toBeNull();
    expect($("[data-badge=untrusted]")).toBeNull();
    expect(toasts.success).toHaveBeenLastCalledWith("Repository trusted");
  });

  it("keeps the project with reduced trust when declined, and can ask again", async () => {
    await open();
    await addFolder("/work/hooks");
    $("[data-trust=decline]")!.click();
    await flushPromises();
    expect(calls("repository.trust")).toEqual([{ path: "/work/hooks", config_hash: "a".repeat(64), decision: "decline" }]);
    expect($("[data-trust-prompt]")).toBeNull();
    expect(names()).toEqual(["hooks"]);
    expect($("[data-badge=untrusted]")).not.toBeNull();

    $("[data-action=review-trust]")!.click();
    await flushPromises();
    expect(calls("repository.inspect")).toEqual([{ path: "/work/hooks" }]);
    expect($("[data-trust-prompt]")).not.toBeNull();
  });

  it("stays open when the native confirmation is cancelled", async () => {
    fake.setTrustConfirmed(false);
    await open();
    await addFolder("/work/hooks");
    $("[data-trust=trust]")!.click();
    await flushPromises();
    expect($("[data-trust-prompt]")).not.toBeNull();
    expect(toasts.error).not.toHaveBeenCalled();
    expect(fake.trust["/work/hooks"]).toBeUndefined();
  });
});

describe("deleting a project", () => {
  async function archived(path: string) {
    await addFolder(path);
    const list = (await fake.engine.call("project.list", { workspace_id: MINE })) as { projects: { project_id: string }[] };
    const p = list.projects.at(-1)!;
    await fake.engine.call("project.archive", {}, { project_id: p.project_id });
    ($("#show-archived") as HTMLElement).click();
    await flushPromises();
    return p;
  }

  it("is offered only for archived projects, asks for the name, and frees the folder", async () => {
    await open();
    await addFolder("/work/mono/apps/web");
    expect($("[data-action=delete]")).toBeNull();
    const p = await archived("/work/shop");
    $("[data-action=delete]")!.click();
    await flushPromises();
    const dialog = $("[data-delete-project]")!;
    expect(dialog.textContent).toContain('Delete "shop" permanently?');
    expect(dialog.textContent).toContain("Your folder isn't changed");
    expect(dialog.textContent).toContain("/work/shop");
    const confirm = $<HTMLButtonElement>("[data-action=confirm-delete]")!;
    const input = $<HTMLInputElement>("[data-delete-name]")!;
    expect(confirm.disabled).toBe(true);
    input.value = "Shop";
    input.dispatchEvent(new Event("input"));
    await flushPromises();
    expect(confirm.disabled).toBe(true);
    input.value = "shop";
    input.dispatchEvent(new Event("input"));
    await flushPromises();
    expect(confirm.disabled).toBe(false);
    expect((await axe.run(dialog)).violations.map((v) => v.id)).toEqual([]);
    confirm.click();
    await flushPromises();
    expect(calls("project.delete")).toEqual([{ confirm_name: "shop" }]);
    expect(fake.calls.filter((c) => c.method === "project.delete")[0]!.meta).toMatchObject({ project_id: p.project_id });
    expect(toasts.success).toHaveBeenCalledWith('Project "shop" deleted');
    expect($("[data-delete-project]")).toBeNull();
    expect(names()).toEqual(["web"]);
    // The same folder can be added again.
    await addFolder("/work/shop");
    expect(names()).toContain("shop");
  });

  it("closes without deleting when cancelled", async () => {
    await open();
    await archived("/work/shop");
    $("[data-action=delete]")!.click();
    await flushPromises();
    [...document.querySelectorAll<HTMLButtonElement>("[data-delete-project] button")]
      .find((b) => b.textContent?.trim() === "Cancel")!
      .click();
    await flushPromises();
    expect($("[data-delete-project]")).toBeNull();
    expect(calls("project.delete")).toEqual([]);
    expect(names()).toEqual(["shop"]);
  });
});

it("the list has no axe violations", async () => {
  await open();
  await addFolder("/work/shop");
  await addFolder("/work/hooks");
  $("[data-trust=decline]")!.click();
  await flushPromises();
  expect((await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } })).violations.map((v) => v.id)).toEqual([]);
});
