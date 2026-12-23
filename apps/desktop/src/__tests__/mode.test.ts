// Guided and advanced modes (FR-15, UX §7; E09-07): the mode in effect (the project's own,
// else the global one), the components that read it, and the root's density.
import { flushPromises, mount } from "@vue/test-utils";
import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { defineComponent, h } from "vue";
import { createMemoryHistory } from "vue-router";
import { createFakeEngine, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");
const { useMode } = await import("@/composables/useMode");
const { useSettingsStore } = await import("@/stores/settings");
const { ExplainPanel, GuidedTerm } = await import("@/components/veltrix");
const { TooltipProvider } = await import("@/components/ui/tooltip");

const PROJECT = "0190f6a0-0000-7000-8000-0000000000aa";
const mounted: { unmount(): void }[] = [];

beforeEach(() => {
  fake = createFakeEngine();
  fake.projects[PROJECT] = { mode: null };
  setActivePinia(createPinia());
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
  delete document.documentElement.dataset.mode;
  delete document.documentElement.dataset.density;
});

/** The settings store as loaded from the fake engine. */
async function loaded() {
  const settings = useSettingsStore();
  await settings.load();
  return settings;
}

/** Mounts `render` with the active Pinia and a tooltip provider. */
function show(render: () => ReturnType<typeof h>) {
  const w = mount(defineComponent({ render: () => h(TooltipProvider, () => render()) }), {
    attachTo: document.body,
  });
  mounted.push(w);
  return w;
}

/** useMode for `projectId`, from inside a component. */
function modeOf(projectId?: string) {
  let api!: ReturnType<typeof useMode>;
  show(() =>
    h(
      defineComponent({
        setup() {
          api = useMode(projectId);
          return () => h("span");
        },
      }),
    ),
  );
  return api;
}

const stateChanges = () =>
  fake.calls.filter((c) => !["settings.get", "engine.status", "job.list", "runtime.guide", "update_check", "workspace.list", "project.list", "approval.list"].includes(c.method));

describe("the mode in effect", () => {
  it("is the global mode, guided for new installs", async () => {
    await loaded();
    const m = modeOf();
    expect(m.mode.value).toBe("guided");
    expect(m.guided.value).toBe(true);
    expect(m.source.value).toBe("global");
    fake.settings.mode = "advanced";
    await useSettingsStore().load();
    expect(m.advanced.value).toBe(true);
  });

  it("is a project's own mode when it has one, without touching the global mode", async () => {
    await loaded();
    const m = modeOf(PROJECT);
    await flushPromises();
    // The project's settings are read once, with meta.project_id.
    expect(fake.calls.filter((c) => c.method === "settings.get").at(-1)?.meta).toEqual({ project_id: PROJECT });
    expect([m.mode.value, m.source.value]).toEqual(["guided", "global"]);

    await m.set("advanced");
    expect(stateChanges()).toEqual([
      { method: "settings.project.set", input: { mode: "advanced" }, meta: { project_id: PROJECT } },
    ]);
    expect([m.mode.value, m.source.value]).toEqual(["advanced", "project"]);
    expect(fake.settings.mode).toBe("guided");
    // Elsewhere, the global mode still applies.
    expect(modeOf().mode.value).toBe("guided");

    await m.follow();
    expect(fake.projects[PROJECT]!.mode).toBeNull();
    expect([m.mode.value, m.source.value]).toEqual(["guided", "global"]);
  });

  it("is the global mode while a project's settings can't be read", async () => {
    await loaded();
    const m = modeOf("0190f6a0-0000-7000-8000-0000000000ff");
    await flushPromises();
    expect(m.mode.value).toBe("guided");
  });

  it("changes only the mode setting when switched without a project", async () => {
    await loaded();
    const m = modeOf();
    await m.set("advanced");
    expect(stateChanges()).toEqual([{ method: "settings.set", input: { values: { mode: "advanced" } }, meta: undefined }]);
    expect(m.mode.value).toBe("advanced");
  });
});

describe("components that read the mode", () => {
  it("GuidedTerm uses the guided term in guided mode and the technical one in advanced mode", async () => {
    await loaded();
    const w = show(() => h("p", [h(GuidedTerm, { id: "migration", lower: true }), " and ", h(GuidedTerm, { id: "dag" })]));
    const terms = () => w.findAll("[data-term]").map((t) => t.text());
    expect(terms()).toEqual(["database update", "Order of steps"]);
    await useSettingsStore().update({ mode: "advanced" });
    await flushPromises();
    // Acronyms keep their capitals.
    expect(terms()).toEqual(["migration", "DAG"]);
  });

  it("GuidedTerm follows the project it names", async () => {
    fake.projects[PROJECT]!.mode = "advanced";
    await loaded();
    const w = show(() => h(GuidedTerm, { id: "host_key", projectId: PROJECT }));
    await flushPromises();
    expect(w.find("[data-term]").text()).toBe("Host key");
  });

  it("ExplainPanel opens its depth first in advanced mode only", async () => {
    await loaded();
    const panel = (props = {}) =>
      show(() => h(ExplainPanel, props, { default: () => "Short.", more: () => h("p", "Long.") }));
    const expanded = (w: ReturnType<typeof show>) => w.find("button[aria-controls]").attributes("aria-expanded");
    expect(expanded(panel())).toBe("false");
    await useSettingsStore().update({ mode: "advanced" });
    expect(expanded(panel())).toBe("true");
    // An explicit choice wins.
    expect(expanded(panel({ defaultOpen: false }))).toBe("false");
  });
});

describe("the app", () => {
  it("marks the root with the mode and its density, and switches without changing anything else", async () => {
    const router = createAppRouter(createMemoryHistory());
    await router.push("/settings/mode");
    await router.isReady();
    const w = mount(App, { global: { plugins: [createPinia(), router] }, attachTo: document.body });
    mounted.push(w);
    await flushPromises();
    fake.connect();
    await settle();
    await flushPromises();
    await vi.dynamicImportSettled();
    await flushPromises();
    const root = document.documentElement;
    expect([root.dataset.mode, root.dataset.density]).toEqual(["guided", "comfortable"]);

    document.querySelector<HTMLElement>("#mode-advanced")!.click();
    await flushPromises();
    expect([root.dataset.mode, root.dataset.density]).toEqual(["advanced", "compact"]);
    expect(stateChanges()).toEqual([{ method: "settings.set", input: { values: { mode: "advanced" } }, meta: undefined }]);
  });
});
