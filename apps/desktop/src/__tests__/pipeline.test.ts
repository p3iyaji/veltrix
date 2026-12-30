// The Pipeline tab (UX S-08, §12.3; E21-01, owner decisions 2026-12-18): the folder's
// pipeline.json as a graph or a list of one model, its findings, keyboard navigation in both
// views, the stage details, Tidy up, the list by default above 100 stages, and the states with
// no pipeline or an unreadable one.
import { EngineError } from "@veltrix/ipc-client";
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
const { forgetDrafts } = await import("@/components/pipeline/model");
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
  forgetDrafts();
  fake = createFakeEngine();
  fake.answers["pipeline.get"] = () => present();
  fake.answers["pipeline.validate"] = () => ({ valid: true, findings: [] });
  // The folder on disk: what pipeline.save writes, pipeline.get reads.
  let disk: Record<string, unknown> = PIPELINE;
  fake.answers["pipeline.get"] = () => present({ pipeline: disk });
  fake.answers["pipeline.save"] = (input: { pipeline: Record<string, unknown>; layout: unknown }) => {
    disk = input.pipeline;
    return { written: [".veltrix/pipeline.json", ...(input.layout ? [".veltrix/ui/pipeline.layout.json"] : [])], config_hash: "h", approved_changes: 0 };
  };
  fake.answers["git.commit"] = () => ({ sha: "abcdef1234567890" });
  fake.answers["secret.list"] = () => ({
    secrets: [{ name: "API_TOKEN", description: null, version: 3, created_at: "t", updated_at: "t" }],
  });
  fake.answers["git.hooks.status"] = () => hooks({});
  fake.answers["trigger.status"] = () => ({ project_id: "p", triggers: [], schedules: [] });
});

/** A git.hooks.* result: every event not installed unless `states` says otherwise. */
function hooks(states: Record<string, Record<string, unknown>>, trusted = true) {
  return {
    hooks_dir: "/work/shop/.git/hooks",
    launcher: "/data/bin/veltrix-trigger",
    trusted,
    events: ["post-commit", "post-merge", "pre-push"].map((event) => ({
      event,
      state: "not_installed",
      manager: null,
      hooks_path: null,
      snippet: null,
      other_content: false,
      ...states[event],
    })),
  };
}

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
/** Waits out the draft check's pause after an edit. */
const checked = async () => {
  await new Promise((r) => setTimeout(r, 350));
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
    expect($$("[data-node=tests] span.truncate").map((s) => s.textContent)).toEqual(["Unit tests", "Tests"]);
    expect($("[data-action=tidy]")).not.toBeNull();
    await click("[data-action=tidy]");
    expect($$("[data-node]")).toHaveLength(4);
  });

  it("says how to edit a stage, and opens it from Edit stage once one is selected", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    expect(text("[data-hint=edit-stage]")).toBe("Double-click a stage, or select it and press Enter, to edit it.");
    const edit = $<HTMLButtonElement>("[data-action=edit-stage]")!;
    expect(edit.textContent!.trim()).toBe("Edit stage…");
    expect(edit.disabled).toBe(true);
    await press("ArrowRight");
    await press("ArrowRight");
    await press("ArrowDown");
    expect($("[data-node=tests]")!.dataset.selected).toBe("true");
    expect(edit.disabled).toBe(false);
    await click("[data-action=edit-stage]");
    expect(text("[data-section=inspector] h2")).toBe("Unit tests");
    expect($("#stage-field-allow_failure")).not.toBeNull();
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
    expect($<HTMLInputElement>("#stage-field-id")!.value).toBe("tests");
    expect($<HTMLSelectElement>("#stage-field-type")!.value).toBe("test");
    expect($$("[data-inspector-dependency]").map((d) => d.dataset.inspectorDependency)).toEqual(["install"]);
    await press("Escape");
    expect($("[data-section=inspector]")).toBeNull();

    // The list view: the same model, in run order, with the same selection and keys.
    await click("[data-action=view-list]");
    expect($("[data-view=graph]")).toBeNull();
    expect($$("[data-row]").map((r) => r.dataset.row)).toEqual(["install", "lint", "tests", "build"]);
    expect($("[data-row=tests]")!.getAttribute("aria-current")).toBe("true");
    await press("ArrowRight");
    expect($("[data-row=build]")!.getAttribute("aria-current")).toBe("true");
    expect($$("[data-row=build] [data-dependency]").map((d) => d.dataset.dependency)).toEqual(["lint", "tests"]);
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
    expect($("[data-finding=P001] [data-action=choose-finding]")!.getAttribute("aria-label")).toBe(
      "Error P001: lint depends on a stage that doesn't exist. In lint › depends_on.",
    );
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

  it("adds a stage after the selected one, choosing its type, with undo and redo", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    expect($("[data-section=draft]")).toBeNull();
    await press("ArrowRight");
    await press("a");
    expect(text("[data-section=type-picker]")).toContain("It runs after install.");
    await click("[data-section=type-picker] [data-type=test]");
    expect($("[data-section=type-picker]")).toBeNull();
    expect($("[data-node=tests-2]")!.dataset.selected).toBe("true");
    expect(text("[data-section=draft]")).toContain("Unsaved changes");
    expect(text("[data-section=findings]")).toBe("Checking your changes…");
    await checked();
    expect(text("[data-section=findings]")).toBe("The pipeline is valid.");
    expect(fake.calls.filter((c) => c.method === "pipeline.validate").at(-1)!.input).toMatchObject({
      pipeline: { stages: expect.arrayContaining([expect.objectContaining({ id: "tests-2", type: "test", depends_on: ["install"] })]) },
    });
    await click("[data-action=undo]");
    expect($("[data-node=tests-2]")).toBeNull();
    expect($("[data-section=draft]")).toBeNull();
    await click("[data-action=redo]");
    expect($("[data-node=tests-2]")).not.toBeNull();
    // Delete removes the selected stage; the toolbar does too.
    await press("Delete");
    expect($("[data-node=tests-2]")).toBeNull();
    await click("[data-action=undo]");
    await click("[data-action=delete-stage]");
    expect($("[data-node=tests-2]")).toBeNull();
  });

  it("edits dependencies in the list, with a picker only when opened", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await click("[data-action=view-list]");
    expect($$("[data-picker]")).toHaveLength(0);
    await click("[data-row=tests] [data-action=add-dependency]");
    const picker = $<HTMLSelectElement>("[data-row=tests] [data-picker]")!;
    expect(document.activeElement).toBe(picker);
    // Only stages that wouldn't loop or repeat: not tests itself, install, or build after it.
    expect([...picker.options].slice(1).map((o) => o.value)).toEqual(["lint"]);
    // Keys in the picker are the picker's.
    picker.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    await settled();
    expect($("[data-row][aria-current=true]")).toBeNull();
    picker.value = "lint";
    picker.dispatchEvent(new Event("change"));
    await settled();
    await click("[data-row=tests] [data-action=confirm-dependency]");
    expect($$("[data-row=tests] [data-dependency]").map((d) => d.dataset.dependency)).toEqual(["install", "lint"]);
    await click("[data-row=tests] [data-dependency=install] [data-action=remove-dependency]");
    expect($$("[data-row=tests] [data-dependency]").map((d) => d.dataset.dependency)).toEqual(["lint"]);
    await click("[data-row=lint] [data-action=delete]");
    expect($("[data-row=lint]")).toBeNull();
    expect($$("[data-row=tests] [data-dependency]")).toHaveLength(0);
  });

  it("keeps the draft when leaving the tab, and says when the file changed on disk", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await click("[data-action=add-stage]");
    await click("[data-section=type-picker] [data-type=custom]");
    expect($("[data-node=custom]")).not.toBeNull();
    $<HTMLAnchorElement>("[data-tab=project]")!.click();
    await settled();
    $<HTMLAnchorElement>("[data-tab=project-pipeline]")!.click();
    await settled();
    expect($("[data-node=custom]")).not.toBeNull();
    expect($("[data-section=changed-on-disk]")).toBeNull();

    // Changed on disk under the draft.
    fake.answers["pipeline.get"] = () => present({ pipeline: { ...PIPELINE, name: "Changed" } });
    $<HTMLAnchorElement>("[data-tab=project]")!.click();
    await settled();
    $<HTMLAnchorElement>("[data-tab=project-pipeline]")!.click();
    await settled();
    expect(text("[data-section=changed-on-disk]")).toContain("changed on disk");
    await click("[data-action=discard]");
    expect($("[data-node=custom]")).toBeNull();
    expect($("[data-section=changed-on-disk]")).toBeNull();
    expect($("[data-section=draft]")).toBeNull();
  });

  it("edits a stage's fields in the inspector, showing the draft's findings by field", async () => {
    fake.answers["pipeline.validate"] = (input: { pipeline: { stages: { id: string; timeout?: string }[] } }) => {
      const i = input.pipeline.stages.findIndex((st) => st.timeout === "soon");
      return i < 0
        ? { valid: true, findings: [] }
        : { valid: false, findings: [{ file: ".veltrix/pipeline.json", pointer: `/stages/${i}/timeout`, rule: "S:pattern", severity: "error", message: "Use a duration such as 10m.", explanation_id: "config.schema" }] };
    };
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await press("ArrowRight");
    await press("ArrowRight");
    await press("ArrowDown");
    await press("Enter");
    const change = async (sel: string, value: string) => {
      const el = $<HTMLInputElement>(sel)!;
      el.value = value;
      el.dispatchEvent(new Event("change"));
      await settled();
    };
    // A text field: the graph follows; an invalid value shows its finding under the field.
    await change("#stage-field-name", "Feature tests");
    expect($$("[data-node=tests] span.truncate")[0]!.textContent).toBe("Feature tests");
    await change("#stage-field-timeout", "soon");
    await checked();
    expect(text("[data-field=stage-field-timeout] [data-problems]")).toBe("Use a duration such as 10m.");
    expect($("#stage-field-timeout")!.getAttribute("aria-invalid")).toBe("true");
    expect(text("[data-section=findings]")).toBe("1 error, no warnings in pipeline.json.");
    await click("[data-action=undo]");
    await checked();
    expect($("[data-field=stage-field-timeout] [data-problems]")).toBeNull();

    // A list: commands as rows.
    expect($$("[data-field=stage-field-commands] input").map((i) => (i as HTMLInputElement).value)).toEqual(["pest"]);
    await click("[data-field=stage-field-commands] [data-action=add-row]");
    await change("[data-field=stage-field-commands] [data-new-row]", "pest --parallel");
    expect($$("[data-field=stage-field-commands] input").map((i) => (i as HTMLInputElement).value)).toEqual(["pest", "pest --parallel"]);

    // Renaming follows into the graph and every reference.
    await change("#stage-field-id", "feature");
    expect($("[data-node=feature]")).not.toBeNull();
    expect($<HTMLInputElement>("#stage-field-id")!.value).toBe("feature");
    expect($$("[data-section=inspector] [data-inspector-dependency]").map((d) => d.dataset.inspectorDependency)).toEqual(["install"]);
    await change("#stage-field-id", "lint");
    expect(text("[data-section=refusal]")).toBe("Another stage is already called lint.");

    // Changing the type keeps what the new type has.
    const type = $<HTMLSelectElement>("#stage-field-type")!;
    type.value = "manual_approval";
    type.dispatchEvent(new Event("change"));
    await settled();
    expect($("[data-group=runs]")).toBeNull();
    expect($("#stage-field-instructions")).not.toBeNull();
    expect(text("[data-node=feature]")).toContain("Approval");
  });

  it("lists problems in a panel: choosing one goes to its field, fixes apply one at a time, stages get badges", async () => {
    const finding = (pointer: string, rule: string, severity: string, message: string, fix?: unknown) =>
      ({ file: ".veltrix/pipeline.json", pointer, rule, severity, message, explanation_id: "config.x", ...(fix ? { fix } : {}) });
    fake.answers["pipeline.get"] = () =>
      present({
        pipeline: { ...PIPELINE, triggers: [{ type: "git_poll", branches: ["nope"] }], stages: PIPELINE.stages.map((st) => (st.id === "tests" ? { ...st, timout: "5m" } : st)) },
        findings: [
          finding("/triggers/0", "P021", "warning", "The branch filter matches no branch."),
          finding("/stages/2/timout", "S:additionalProperties", "error", "Unknown field timout. Did you mean timeout?", { kind: "rename", pointer: "/stages/2/timout", to: "timeout" }),
          finding("/stages/2/when/branches/0", "P030", "warning", "No such branch."),
        ],
      });
    fake.answers["pipeline.validate"] = (input: { pipeline: { stages: Record<string, unknown>[] } }) => ({
      valid: true,
      findings: input.pipeline.stages.some((st) => "timout" in st)
        ? [finding("/stages/2/timout", "S:additionalProperties", "error", "Unknown field timout. Did you mean timeout?", { kind: "rename", pointer: "/stages/2/timout", to: "timeout" })]
        : [],
    });
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    // Errors first; each says where it is.
    expect($$("[data-section=panel] [data-finding]").map((f) => f.dataset.finding)).toEqual(["S:additionalProperties", "P021", "P030"]);
    expect($("[data-finding=P021] [data-action=choose-finding]")!.getAttribute("aria-label")).toContain("In the triggers.");
    expect(text("[data-badge=tests]")).toBe("1 error");
    expect($("[data-badge=lint]")).toBeNull();

    // Choosing goes to the stage and the field.
    await click("[data-finding=P030] [data-action=choose-finding]");
    expect($("[data-node=tests]")!.dataset.selected).toBe("true");
    expect(text("[data-section=inspector] h2")).toBe("Unit tests");
    expect(document.activeElement?.closest("[data-field]")?.getAttribute("data-field")).toBe("stage-field-branches");
    // Outside stages: Pipeline settings open at the field (E21-05).
    await click("[data-finding=P021] [data-action=choose-finding]");
    expect($("[data-section=inspector]")).toBeNull();
    expect($("[data-section=settings]")).not.toBeNull();
    expect(document.activeElement?.id).toBe("trigger-0-type");
    await click("[data-finding='S:additionalProperties'] [data-action=choose-finding]");
    expect($("[data-section=settings]")).toBeNull();

    // A fix, applied once, undone.
    expect(text("[data-finding='S:additionalProperties'] [data-action=apply-fix]")).toBe("Rename timout to timeout");
    expect($("[data-finding=P021] [data-action=apply-fix]")).toBeNull();
    await click("[data-finding='S:additionalProperties'] [data-action=apply-fix]");
    expect($<HTMLInputElement>("#stage-field-timeout")!.value).toBe("5m");
    await checked();
    expect($("[data-section=panel]")).toBeNull();
    expect($("[data-badge=tests]")).toBeNull();
    await click("[data-action=undo]");
    await checked();
    expect(text("[data-badge=tests]")).toBe("1 error");
    // The panel and the badges pass the accessibility check, in both views.
    for (const v of ["graph", "list"]) {
      await click(`[data-action=view-${v}]`);
      const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
      expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
    }
  });

  it("edits the pipeline's settings: general, defaults, triggers and secrets with their vault status", async () => {
    fake.answers["pipeline.get"] = () => present({ pipeline: { ...PIPELINE, secrets: [{ name: "API_TOKEN" }] } });
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await click("[data-action=open-settings]");
    expect($("[data-section=settings]")).not.toBeNull();
    const change = async (sel: string, value: string) => {
      const el = $<HTMLInputElement | HTMLSelectElement>(sel)!;
      el.value = value;
      el.dispatchEvent(new Event("change"));
      await settled();
    };
    const draft = () => fake.calls.filter((c) => c.method === "pipeline.validate").at(-1)!.input as { pipeline: Record<string, unknown> };

    await change("#pipeline-field-name", "Shop");
    await change("#pipeline-field-concurrency", "cancel_previous");
    await change("#pipeline-field-default-timeout", "20m");
    await change("#pipeline-field-default-memory", "4096");

    // Triggers: added by type; a new type keeps what it shares (branches).
    await click("[data-action=add-trigger]");
    expect($$("[data-trigger]")).toHaveLength(1);
    expect($$("[data-field=trigger-0-branches] input").map((i) => (i as HTMLInputElement).value)).toEqual(["main"]);
    await change("#trigger-0-interval", "10m");
    await change("#trigger-0-type", "git_hook");
    expect($<HTMLInputElement>("[data-hook-event=pre-push]")!.checked).toBe(false);
    $<HTMLInputElement>("[data-hook-event=pre-push]")!.click();
    await settled();
    await change("#pipeline-new-trigger", "schedule");
    await click("[data-action=add-trigger]");
    await change("#trigger-1-cron", "0 3 * * 1-5");
    await checked();
    expect(draft().pipeline).toMatchObject({
      name: "Shop",
      concurrency: "cancel_previous",
      defaults: { timeout: "20m", resources: { memory_mb: 4096 } },
      triggers: [{ type: "git_hook", branches: ["main"], events: ["pre-push"] }, { type: "schedule", cron: "0 3 * * 1-5" }],
    });
    expect(draft().pipeline.triggers).toEqual([{ type: "git_hook", branches: ["main"], events: ["pre-push"] }, { type: "schedule", cron: "0 3 * * 1-5" }]);
    $$("[data-trigger='0'] [data-action=remove-trigger]")[0]!.click();
    await settled();
    expect($$("[data-trigger]")).toHaveLength(1);

    // Secrets: declarations, with whether the vault has a value (names only).
    expect(text("[data-secret=API_TOKEN] [data-secret-value]")).toBe("Value set (version 3).");
    await click("[data-action=add-secret]");
    // Not saved yet: its value can be set once the pipeline is saved (E27-02).
    expect(text("[data-secret=NEW_SECRET_1] [data-secret-value]")).toBe("Save the file first; then its value can be set.");
    await change("#secret-1-name", "DEPLOY_KEY");
    expect($("[data-secret=DEPLOY_KEY]")).not.toBeNull();
    expect(fake.calls.filter((c) => c.method === "secret.list")[0]!.input).toEqual({ scope: "pipeline" });

    // One undo step per change.
    await click("[data-action=undo]");
    expect($("[data-secret=NEW_SECRET_1]")).not.toBeNull();

    const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
    await click("[data-action=close-settings]");
    expect($("[data-section=settings]")).toBeNull();
  });

  it("installs and removes a Git hook trigger's hooks, and shows the line for a hook manager", async () => {
    fake.answers["pipeline.get"] = () =>
      present({ pipeline: { ...PIPELINE, triggers: [{ type: "git_hook", events: ["post-commit", "pre-push"] }] } });
    const snippet = "# .husky/pre-push\nveltrix-trigger --event pre-push\n";
    let installed = false;
    const now = () =>
      hooks({
        "post-commit": installed ? { state: "installed" } : {},
        "pre-push": { state: "managed", manager: "husky", snippet },
      });
    fake.answers["git.hooks.status"] = now;
    fake.answers["git.hooks.install"] = () => {
      installed = true;
      return now();
    };
    fake.answers["git.hooks.remove"] = () => {
      installed = false;
      return now();
    };
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await click("[data-action=open-settings]");

    // Only the trigger's events, each with its state; nothing is installed on its own.
    expect($$("[data-section=git-hooks] [data-hook]").map((h) => `${h.dataset.hook}:${h.dataset.state}`)).toEqual([
      "post-commit:not_installed",
      "pre-push:managed",
    ]);
    expect(fake.calls.some((c) => c.method === "git.hooks.install")).toBe(false);
    expect(text("[data-hook=pre-push]")).toContain("Husky manages this hook");
    expect(text("[data-hook=pre-push] [data-snippet]")).toContain("--event pre-push");
    await click("[data-hook=pre-push] [data-action=copy-snippet]");
    expect(writeText).toHaveBeenCalledWith(snippet);

    await click("[data-action=install-hooks]");
    expect(fake.calls.filter((c) => c.method === "git.hooks.install").map((c) => c.input)).toEqual([{ events: ["post-commit"] }]);
    expect($("[data-hook=post-commit]")!.dataset.state).toBe("installed");
    expect($("[data-action=install-hooks]")).toBeNull();

    const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);

    await click("[data-action=remove-hooks]");
    expect(fake.calls.filter((c) => c.method === "git.hooks.remove").map((c) => c.input)).toEqual([{ events: ["post-commit"] }]);
    expect($("[data-hook=post-commit]")!.dataset.state).toBe("not_installed");
  });

  it("shows a polling trigger's last and next check, its error, and checks now", async () => {
    fake.answers["pipeline.get"] = () =>
      present({ pipeline: { ...PIPELINE, triggers: [{ type: "git_poll", branches: ["main"] }, { type: "git_poll", branches: ["dev"] }] } });
    const soon = new Date(Date.now() + 4 * 60_000).toISOString();
    const ago = new Date(Date.now() - 60_000).toISOString();
    const polled = (failures: number) => ({
      project_id: "p",
      schedules: [],
      triggers: [
        {
          key: "git_poll:origin:main",
          remote: "origin",
          branches: ["main"],
          interval_seconds: 300,
          last_checked_at: ago,
          next_check_at: soon,
          failures,
          last_error: failures ? "could not read from remote repository" : null,
          seen: [{ branch: "main", commit: "0123456789abcdef0123456789abcdef01234567", last_run_at: null }],
        },
      ],
    });
    fake.answers["trigger.status"] = () => polled(2);
    fake.answers["trigger.check"] = () => polled(0);
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await click("[data-action=open-settings]");

    const [main, dev] = $$("[data-section=poll-status]");
    expect(main!.querySelector("[data-last-checked]")!.textContent).toContain("1 min. ago");
    expect(main!.querySelector("[data-next-check]")!.textContent).toContain("in 4 min.");
    expect(main!.querySelector("[data-seen=main]")!.textContent!.trim()).toBe("0123456");
    expect(main!.querySelector("[data-poll-error]")!.textContent).toContain("2 in a row");
    // A trigger only in the draft isn't polled yet.
    expect(dev!.querySelector("[data-not-polled]")).not.toBeNull();

    const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);

    main!.querySelector<HTMLButtonElement>("[data-action=check-now]")!.click();
    await settled();
    expect(fake.calls.filter((c) => c.method === "trigger.check")).toHaveLength(1);
    expect($$("[data-section=poll-status]")[0]!.querySelector("[data-poll-error]")).toBeNull();
  });

  it("shows a schedule's next and last run and its missed runs", async () => {
    fake.answers["pipeline.get"] = () =>
      present({
        pipeline: {
          ...PIPELINE,
          triggers: [
            { type: "schedule", cron: "0  3 * * *" },
            { type: "schedule", cron: "0 4 * * 1", ref: "release" },
          ],
        },
      });
    fake.answers["trigger.status"] = () => ({
      project_id: "p",
      triggers: [],
      schedules: [
        {
          key: "schedule:0 3 * * *",
          cron: "0 3 * * *",
          ref: "HEAD",
          catch_up: false,
          next_run_at: "2026-12-24T08:00:00Z",
          last_run_at: new Date(Date.now() - 3_600_000).toISOString(),
          missed: 2,
        },
      ],
    });
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await click("[data-action=open-settings]");

    const [daily, weekly] = $$("[data-section=schedule-status]");
    // The same schedule however its spaces are written.
    expect(daily!.querySelector("[data-next-run] time")!.getAttribute("datetime")).toBe("2026-12-24T08:00:00Z");
    expect(daily!.querySelector("[data-last-run]")!.textContent).toContain("1 hr. ago");
    expect(daily!.querySelector("[data-missed]")!.textContent!.trim()).toBe("2 runs while VELTRIX or the computer was off");
    // Not in the last commit yet (another ref is another schedule).
    expect(weekly!.querySelector("[data-not-scheduled]")).not.toBeNull();

    const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
  });

  it("can't install hooks in an untrusted repository", async () => {
    fake.answers["pipeline.get"] = () => present({ pipeline: { ...PIPELINE, triggers: [{ type: "git_hook", events: ["post-merge"] }] } });
    fake.answers["git.hooks.status"] = () => hooks({}, false);
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await click("[data-action=open-settings]");
    expect($("[data-untrusted]")).not.toBeNull();
    expect($<HTMLButtonElement>("[data-action=install-hooks]")!.disabled).toBe(true);
  });

  it("sets a pipeline secret's value from the settings, without a native dialog's help", async () => {
    let stored: Record<string, unknown>[] = [];
    fake.answers["secret.list"] = () => ({ secrets: structuredClone(stored) });
    fake.answers["secret.set"] = (input: { name: string }) => {
      stored = [{ name: input.name, description: null, version: 1, created_at: "t", updated_at: "t" }];
      return { name: input.name, version: 1, replaced: false };
    };
    fake.answers["pipeline.get"] = () => present({ pipeline: { ...PIPELINE, secrets: [{ name: "API_TOKEN" }] } });
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await click("[data-action=open-settings]");
    expect(text("[data-secret=API_TOKEN] [data-secret-value]")).toBe("No value yet.");
    await click("[data-secret=API_TOKEN] [data-action=set-secret]");
    const el = $<HTMLInputElement>("[data-secret=API_TOKEN] input[name=secret_value]")!;
    el.value = "tok-123";
    el.dispatchEvent(new Event("input"));
    await settled();
    await click("[data-secret=API_TOKEN] [data-action=save-secret]");
    expect(fake.calls.filter((c) => c.method === "secret.set").at(-1)).toMatchObject({
      input: { scope: "pipeline", name: "API_TOKEN", value: "tok-123" },
      meta: { project_id: id },
    });
    expect(text("[data-secret=API_TOKEN] [data-secret-value]")).toBe("Value set (version 1).");
    expect(document.body.innerHTML).not.toContain("tok-123");
  });

  it("says when the vault can't be checked", async () => {
    fake.answers["secret.list"] = () => {
      throw new Error("vault locked");
    };
    fake.answers["pipeline.get"] = () => present({ pipeline: { ...PIPELINE, secrets: [{ name: "API_TOKEN" }] } });
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await click("[data-action=open-settings]");
    expect(text("[data-secret=API_TOKEN] [data-secret-value]")).toBe("Couldn't check the vault");
  });

  it("saves the draft, then offers a commit without the generated trailer", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    expect($<HTMLButtonElement>("[data-action=save]")!.disabled).toBe(true);
    await press("ArrowRight");
    await press("a");
    await click("[data-section=type-picker] [data-type=custom]");
    await checked();
    await click("[data-action=save]");
    const call = fake.calls.filter((c) => c.method === "pipeline.save").at(-1)!;
    expect(call.input).toMatchObject({ base: PIPELINE, overwrite: false });
    // The new stage has a place, so the layout is saved with it.
    expect(Object.keys((call.input as { layout: { nodes: object } }).layout.nodes)).toContain("custom");
    expect((call.input as { pipeline: { stages: { id: string }[] } }).pipeline.stages.map((st) => st.id)).toContain("custom");
    // Saved: no draft any more, the file reloaded, and the commit offer.
    expect($("[data-section=draft]")).toBeNull();
    expect($("[data-node=custom]")).not.toBeNull();
    expect($<HTMLInputElement>("#pipeline-commit-message")!.value).toBe("Update the pipeline");
    const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
    await click("[data-action=commit]");
    expect(fake.calls.filter((c) => c.method === "git.commit").at(-1)!.input).toEqual({
      message: "Update the pipeline",
      paths: [".veltrix/pipeline.json", ".veltrix/ui/pipeline.layout.json"],
      generated: false,
    });
    expect($("[data-section=commit]")).toBeNull();
  });

  it("saves the layout once stages moved", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    const { draftFor } = await import("@/components/pipeline/model");
    draftFor(id).move("build", { x: 999, y: 5 });
    await settled();
    expect($<HTMLButtonElement>("[data-action=save]")!.disabled).toBe(false);
    await click("[data-action=save]");
    const call = fake.calls.filter((c) => c.method === "pipeline.save").at(-1)!;
    expect((call.input as { layout: { nodes: Record<string, unknown> } }).layout.nodes.build).toEqual({ x: 999, y: 5 });
    expect(text("[data-section=commit]")).toContain("Commit the saved files?");
  });

  it("refuses when the file changed on disk, offering to save over it or discard", async () => {
    let drift = true;
    fake.answers["pipeline.save"] = (input: { overwrite?: boolean }) => {
      if (drift && !input.overwrite) {
        throw new EngineError({ code: -32000, message: "changed", data: { code: "VALIDATION_CONFIG_DRIFT", message: "changed", retryable: false, explanation_id: "validation.config_drift", details: { reason: "changed_on_disk" } } } as never);
      }
      return { written: [".veltrix/pipeline.json"], config_hash: "h", approved_changes: 0 };
    };
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await press("ArrowRight");
    await press("Delete");
    await checked();
    await click("[data-action=save]");
    expect(text("[data-section=conflict]")).toContain("changed on disk since you started editing");
    expect($("[data-section=draft]")).not.toBeNull();
    await click("[data-action=overwrite]");
    expect(fake.calls.filter((c) => c.method === "pipeline.save").at(-1)!.input).toMatchObject({ overwrite: true });
    expect($("[data-section=conflict]")).toBeNull();
    drift = false;
  });

  it("never saves an invalid draft, and keeps it when the confirmation is declined", async () => {
    fake.answers["pipeline.validate"] = () => ({
      valid: false,
      findings: [{ file: ".veltrix/pipeline.json", pointer: "/stages/0/timeout", rule: "S:pattern", severity: "error", message: "Bad.", explanation_id: "config.schema" }],
    });
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await press("ArrowRight");
    await press("Delete");
    await checked();
    await click("[data-action=save]");
    expect(text("[data-section=refusal]")).toContain("an invalid pipeline is never saved");
    expect(fake.calls.filter((c) => c.method === "pipeline.save")).toHaveLength(0);

    fake.answers["pipeline.validate"] = () => ({ valid: true, findings: [] });
    fake.answers["pipeline.save"] = () => {
      throw new EngineError({ code: -32000, message: "declined", data: { code: "CONFIRM_DECLINED", message: "declined", retryable: false, explanation_id: "confirm.declined", details: { reason: "dialog" } } } as never);
    };
    await click("[data-action=undo]");
    await press("ArrowRight");
    await press("Delete");
    await checked();
    await click("[data-action=save]");
    expect($("[data-section=draft]")).not.toBeNull();
    expect($("[data-section=commit]")).toBeNull();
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
