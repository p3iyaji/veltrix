// The Pipeline tab (UX S-08, §12.3; E21-01, owner decisions 2026-12-18): the folder's
// pipeline.json as a graph or a list of one model, its findings, keyboard navigation in both
// views, the stage details, Tidy up, the list by default above 100 stages, and the states with
// no pipeline or an unreadable one.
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

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");

const mounted: { unmount(): void }[] = [];
const MINE = "0190f6a0-0000-7000-8000-00000000ws01";
let router: Router;

const PIPELINE = {
  schema_version: 1,
  name: "Laravel",
  stages: [
    { id: "install", type: "dependency_install", commands: ["composer install"] },
    { id: "lint", type: "static_analysis", depends_on: ["install"], commands: ["pint --test"] },
    { id: "tests", name: "Unit tests", type: "test", depends_on: ["install"], commands: ["pest"] },
    { id: "build", type: "image_build", depends_on: ["lint", "tests"] },
  ],
};

function present(extra: Record<string, unknown> = {}) {
  return { state: "present", pipeline: PIPELINE, layout: null, layout_note: null, findings: [], ...extra };
}

beforeEach(() => {
  fake = createFakeEngine();
  fake.answers["pipeline.get"] = () => present();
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
const $$ = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
const text = (sel: string) => $(sel)?.textContent?.replace(/\s+/g, " ").trim();
const click = async (sel: string) => {
  $<HTMLButtonElement>(sel)!.click();
  await settled();
};
const press = async (key: string) => {
  $("[data-section=editor]")!.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  await settled();
};

describe("the Pipeline tab", () => {
  it("is a tab of the project showing the pipeline as a graph, with Tidy up", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}`);
    $<HTMLAnchorElement>("[data-tab=project-pipeline]")!.click();
    await settled();
    expect(router.currentRoute.value.name).toBe("project-pipeline");
    expect(text("[data-section=findings]")).toBe("The pipeline is valid.");
    expect($("[data-view=graph]")).not.toBeNull();
    expect($$("[data-node]").map((n) => n.dataset.node)).toEqual(["install", "lint", "tests", "build"]);
    expect($$("[data-node=tests] span").map((s) => s.textContent)).toEqual(["Unit tests", "Tests"]);
    expect($("[data-action=tidy]")).not.toBeNull();
    await click("[data-action=tidy]");
    expect($$("[data-node]")).toHaveLength(4);
  });

  it("moves between stages with the keyboard in both views, and shows a stage's details", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await press("ArrowRight");
    expect($("[data-node=install]")!.dataset.selected).toBe("true");
    await press("ArrowRight");
    await press("ArrowDown");
    expect($("[data-node=tests]")!.dataset.selected).toBe("true");
    await press("Enter");
    expect(text("[data-section=inspector] h2")).toBe("Unit tests");
    expect($$("[data-section=inspector] dd").map((d) => d.textContent?.trim())).toEqual(["tests", "Tests", "install"]);
    await press("Escape");
    expect($("[data-section=inspector]")).toBeNull();

    // The list view: the same model, in run order, with the same selection and keys.
    await click("[data-action=view-list]");
    expect($("[data-view=graph]")).toBeNull();
    expect($$("[data-row]").map((r) => r.dataset.row)).toEqual(["install", "lint", "tests", "build"]);
    expect($("[data-row=tests]")!.getAttribute("aria-current")).toBe("true");
    await press("ArrowRight");
    expect($("[data-row=build]")!.getAttribute("aria-current")).toBe("true");
    expect(text("[data-row=build]")).toContain("after lint, Unit tests");
    expect($("[data-action=tidy]")).toBeNull();
  });

  it("lists the pipeline's findings and says when the saved layout was ignored", async () => {
    fake.answers["pipeline.get"] = () =>
      present({
        layout_note: "invalid",
        findings: [
          { file: ".veltrix/pipeline.json", pointer: "/stages/1/depends_on/0", rule: "P001", severity: "error", message: "lint depends on a stage that doesn't exist.", explanation_id: "config.pipeline.unknown_stage" },
          { file: ".veltrix/pipeline.json", pointer: "/triggers/0", rule: "P021", severity: "warning", message: "The branch filter matches no branch.", explanation_id: "config.pipeline.branch_matches_nothing" },
        ],
      });
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    expect(text("[data-section=findings]")).toBe("1 error, 1 warning in pipeline.json.");
    expect(text("[data-finding=P001]")).toContain("lint depends on a stage that doesn't exist. /stages/1/depends_on/0");
    expect(text("[data-section=layout-note]")).toContain("laid out automatically");
  });

  it("opens in the list view above 100 stages", async () => {
    const stages = Array.from({ length: 101 }, (_, i) => ({ id: `s${i}`, type: "custom", depends_on: i ? [`s${i - 1}`] : [] }));
    fake.answers["pipeline.get"] = () => present({ pipeline: { schema_version: 1, name: "Big", stages } });
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    expect($("[data-view=list]")).not.toBeNull();
    expect($("[data-view=graph]")).toBeNull();
  });

  it("says when there's no pipeline, or it can't be read", async () => {
    fake.answers["pipeline.get"] = () => ({ state: "missing", pipeline: null, layout: null, layout_note: null, findings: [] });
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    expect(text("[data-section=missing]")).toBe("This project has no pipeline yet.");
    for (const w of mounted.splice(0)) w.unmount();
    document.body.innerHTML = "";

    fake.answers["pipeline.get"] = () => ({
      state: "unreadable", pipeline: null, layout: null, layout_note: null,
      findings: [{ file: "pipeline.json", pointer: "", rule: "S:json", severity: "error", message: "pipeline.json isn't valid JSON.", explanation_id: "config.not_json" }],
    });
    await open(`/projects/${id}/pipeline`);
    expect(text("[data-section=findings]")).toBe("pipeline.json isn't valid JSON.");
    expect($("[data-section=editor]")).toBeNull();
  });

  it("has no accessibility violations", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await press("ArrowRight");
    await press("Enter");
    const graph = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(graph.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
    await click("[data-action=view-list]");
    const list = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(list.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
  });
});
