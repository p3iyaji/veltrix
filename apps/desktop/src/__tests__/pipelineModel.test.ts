// The pipeline editor's model, layout and keys (UX §12.3; spike S7; E21-01): stages from a
// pipeline.json that may not be valid, DAG layers, layer-aware navigation, layout once (the
// file's positions, else automatic), Tidy up, and one key handler.
import { describe, expect, it, vi } from "vitest";
import { handleKey } from "@/components/pipeline/keyboard";
import { autoLayout, NODE_WIDTH } from "@/components/pipeline/layout";
import { applyTo, layersOf, mayConnect, segments, stagesOf, usePipelineModel } from "@/components/pipeline/model";

const PIPELINE = {
  stages: [
    { id: "install", type: "dependency_install" },
    { id: "lint", type: "static_analysis", depends_on: ["install"] },
    { id: "tests", name: "Unit tests", type: "test", depends_on: ["install"] },
    { id: "build", type: "image_build", depends_on: ["lint", "tests"] },
    { id: "staging", type: "deployment", depends_on: ["build"] },
  ],
};

function model() {
  const m = usePipelineModel();
  m.load(PIPELINE, null, autoLayout);
  return m;
}

describe("the pipeline model", () => {
  it("reads stages from a pipeline that may not be valid", () => {
    const s = stagesOf({
      stages: [
        { id: "a", type: "custom" },
        { id: "a", type: "custom" },
        "nope",
        { type: "custom" },
        { id: "b", depends_on: ["a", "ghost", "b", 3] },
      ],
    });
    expect(s.map((x) => [x.id, x.name, x.dependsOn])).toEqual([
      ["a", "a", []],
      ["b", "b", ["a"]],
    ]);
    expect(stagesOf(null)).toEqual([]);
  });

  it("puts stages in DAG layers, in file order, with cycles last", () => {
    expect(layersOf(stagesOf(PIPELINE))).toEqual([["install"], ["lint", "tests"], ["build"], ["staging"]]);
    const cyclic = stagesOf({ stages: [{ id: "a", depends_on: ["b"] }, { id: "b", depends_on: ["a"] }, { id: "c" }] });
    expect(layersOf(cyclic).at(-1)).toEqual(["a", "b"]);
  });

  it("navigates by layer, preferring related stages", () => {
    const m = model();
    m.navigate("right");
    expect(m.selected.value).toBe("install");
    m.navigate("right");
    expect(m.selected.value).toBe("lint");
    m.navigate("down");
    expect(m.selected.value).toBe("tests");
    expect(m.announcement.value).toEqual({ code: "selected", name: "Unit tests" });
    m.navigate("down");
    expect(m.selected.value).toBe("tests");
    m.navigate("right");
    expect(m.selected.value).toBe("build");
    m.navigate("left");
    expect(m.selected.value).toBe("lint");
    m.navigate("left");
    m.navigate("left");
    expect(m.selected.value).toBe("install");
  });

  it("lays out once: the file's positions, else left to right; Tidy up on request", () => {
    const m = model();
    const p = m.positions.value;
    expect(p.install!.x).toBeLessThan(p.lint!.x);
    expect(p.lint!.x).toBe(p.tests!.x);
    expect(p.build!.x - p.lint!.x).toBeGreaterThanOrEqual(NODE_WIDTH);
    const saved = Object.fromEntries(m.stages.value.map((s, i) => [s.id, { x: i * 10, y: 0 }]));
    m.load(PIPELINE, saved, autoLayout);
    expect(m.positions.value.build).toEqual({ x: 30, y: 0 });
    // A file missing a stage is out of date: laid out automatically.
    const partial = Object.fromEntries(Object.entries(saved).filter(([id]) => id !== "staging"));
    m.load(PIPELINE, partial, autoLayout);
    expect(m.positions.value.build).not.toEqual({ x: 30, y: 0 });
    m.move("build", { x: 5, y: 5 });
    expect(m.positions.value.build).toEqual({ x: 5, y: 5 });
    m.tidy(autoLayout);
    expect(m.positions.value.build).toEqual(p.build);
  });
});

describe("the editor's keys", () => {
  const key = (k: string, mods: Partial<KeyboardEvent> = {}) => ({ key: k, altKey: false, ctrlKey: false, metaKey: false, ...mods }) as KeyboardEvent;

  it("moves with arrows, inspects with Enter, closes or clears with Escape", () => {
    const m = model();
    const inspect = vi.fn();
    let open = false;
    const add = vi.fn();
    const actions = { inspect: (id: string) => { open = true; inspect(id); }, close: () => { const was = open; open = false; return was; }, add };
    expect(handleKey(key("Enter"), m, actions)).toBe(false);
    expect(handleKey(key("ArrowDown"), m, actions)).toBe(true);
    expect(m.selected.value).toBe("install");
    expect(handleKey(key("Enter"), m, actions)).toBe(true);
    expect(inspect).toHaveBeenCalledWith("install");
    expect(handleKey(key("Escape"), m, actions)).toBe(true);
    expect(m.selected.value).toBe("install");
    expect(handleKey(key("Escape"), m, actions)).toBe(true);
    expect(m.selected.value).toBeNull();
    expect(handleKey(key("ArrowDown", { metaKey: true }), m, actions)).toBe(false);

    // Editing keys: A asks for a type; Delete removes; Ctrl/Cmd+Z undoes; Shift or Ctrl+Y redoes.
    expect(handleKey(key("a"), m, actions)).toBe(true);
    expect(add).toHaveBeenCalledOnce();
    m.select("staging");
    expect(handleKey(key("Delete"), m, actions)).toBe(true);
    expect(m.byId.value.has("staging")).toBe(false);
    expect(handleKey(key("z", { metaKey: true }), m, actions)).toBe(true);
    expect(m.byId.value.has("staging")).toBe(true);
    expect(handleKey(key("Z", { ctrlKey: true, shiftKey: true }), m, actions)).toBe(true);
    expect(m.byId.value.has("staging")).toBe(false);
    expect(handleKey(key("z", { ctrlKey: true }), m, actions)).toBe(true);
    expect(handleKey(key("y", { ctrlKey: true }), m, actions)).toBe(true);
    expect(m.byId.value.has("staging")).toBe(false);
    expect(handleKey(key("s", { ctrlKey: true }), m, actions)).toBe(false);
  });
});

describe("editing", () => {
  it("adds a stage of a type after the selected one, with a unique ID, beside it", () => {
    const m = model();
    const id = m.addStage("test", "install");
    expect(id).toBe("tests-2");
    expect(m.selected.value).toBe("tests-2");
    expect(m.byId.value.get("tests-2")).toMatchObject({ type: "test", dependsOn: ["install"] });
    // In the file, right after the stage it follows.
    const ids = (m.pipeline.value!.stages as { id: string }[]).map((s) => s.id);
    expect(ids.slice(0, 2)).toEqual(["install", "tests-2"]);
    const p = m.positions.value;
    expect(p["tests-2"]!.x).toBe(p.install!.x + 272);
    expect(m.addStage("deployment", null)).toBe("deploy");
    expect(m.byId.value.get("deploy")!.dependsOn).toEqual([]);
    expect(m.dirty.value).toBe(true);
    expect(m.announcement.value).toEqual({ code: "added", id: "deploy" });
  });

  it("deletes a stage and every dependency on it, selecting a neighbour", () => {
    const m = model();
    m.select("build");
    m.removeStage("build");
    expect(m.byId.value.has("build")).toBe(false);
    expect(m.byId.value.get("staging")!.dependsOn).toEqual([]);
    expect((m.pipeline.value!.stages as Record<string, unknown>[]).find((s) => s.id === "staging")).not.toHaveProperty("depends_on", ["build"]);
    expect(m.selected.value).toBe("staging");
    expect(m.positions.value.build).toBeUndefined();
  });

  it("connects and disconnects, refusing self-links, duplicates and loops", () => {
    const m = model();
    expect(m.connect("build", "build")).toEqual({ code: "self" });
    expect(m.connect("install", "lint")).toEqual({ code: "duplicate", from: "install", to: "lint" });
    expect(m.connect("staging", "install")).toEqual({ code: "loop", from: "staging", to: "install" });
    expect(m.connect("ghost", "install")).toEqual({ code: "no_stage" });
    expect(m.canUndo.value).toBe(false);
    expect(m.connect("tests", "staging")).toBeNull();
    expect(m.byId.value.get("staging")!.dependsOn).toEqual(["build", "tests"]);
    m.disconnect("build", "staging");
    m.disconnect("tests", "staging");
    const staging = (m.pipeline.value!.stages as Record<string, unknown>[]).find((s) => s.id === "staging")!;
    expect(staging).not.toHaveProperty("depends_on");
    expect(m.announcement.value).toEqual({ code: "disconnected", from: "tests", to: "staging" });
  });

  it("undoes and redoes, back to the loaded file, keeping 200 steps", () => {
    const m = model();
    const before = JSON.stringify(m.pipeline.value);
    m.addStage("custom", "staging");
    m.removeStage("lint");
    m.undo();
    expect(m.byId.value.has("lint")).toBe(true);
    expect(m.announcement.value).toEqual({ code: "undone", what: { code: "deleted", name: "lint" } });
    m.undo();
    expect(JSON.stringify(m.pipeline.value)).toBe(before);
    expect(m.dirty.value).toBe(false);
    m.redo();
    expect(m.byId.value.has("custom")).toBe(true);
    // A new edit drops what could be redone.
    m.connect("tests", "staging");
    expect(m.canRedo.value).toBe(false);
    for (let i = 0; i < 250; i++) m.addStage("custom", null);
    let steps = 0;
    while (m.canUndo.value) {
      m.undo();
      steps++;
    }
    expect(steps).toBe(200);
  });

  it("sets and clears fields, one undo step each, leaving empty ones out", () => {
    const m = model();
    m.setField("tests", ["timeout"], "10m");
    m.setField("tests", ["when", "branches"], ["main"]);
    expect(m.byId.value.get("tests")!.raw).toMatchObject({ timeout: "10m", when: { branches: ["main"] } });
    m.setField("tests", ["when", "branches"], []);
    expect(m.byId.value.get("tests")!.raw).not.toHaveProperty("when");
    m.setField("tests", ["timeout"], "10m");
    expect(m.announcement.value).toEqual({ code: "changed", id: "tests", field: "when.branches" });
    m.setField("tests", ["id"], "nope");
    expect(m.byId.value.has("tests")).toBe(true);
    m.undo();
    m.undo();
    m.undo();
    expect(m.dirty.value).toBe(false);
  });

  it("sets pipeline-level fields, never stages or the schema version", () => {
    const m = model();
    m.setPipelineField(["defaults", "timeout"], "20m");
    m.setPipelineField(["triggers"], [{ type: "manual" }]);
    expect(m.pipeline.value).toMatchObject({ defaults: { timeout: "20m" }, triggers: [{ type: "manual" }] });
    expect(m.announcement.value).toEqual({ code: "changedPipeline", field: "triggers" });
    m.setPipelineField(["defaults", "timeout"], undefined);
    expect(m.pipeline.value).not.toHaveProperty("defaults");
    const before = JSON.stringify(m.pipeline.value);
    m.setPipelineField(["stages"], []);
    m.setPipelineField(["schema_version"], 2);
    expect(JSON.stringify(m.pipeline.value)).toBe(before);
    m.undo();
    expect(m.pipeline.value).toHaveProperty("defaults.timeout", "20m");
  });

  it("renames a stage and every reference to it", () => {
    const m = model();
    m.setField("staging", ["release_from"], "build");
    m.select("build");
    expect(m.renameStage("build", "Bad Id")).toEqual({ code: "bad_id", id: "Bad Id" });
    expect(m.renameStage("build", "lint")).toEqual({ code: "id_taken", id: "lint" });
    expect(m.renameStage("build", "image")).toBeNull();
    expect(m.byId.value.get("staging")!.raw).toMatchObject({ depends_on: ["image"], release_from: "image" });
    expect(m.selected.value).toBe("image");
    expect(m.positions.value.image).toBeDefined();
    expect(m.positions.value.build).toBeUndefined();
    m.undo();
    expect(m.byId.value.has("build")).toBe(true);
  });

  it("changes a stage's type, keeping the fields it has and listing the rest", () => {
    const m = model();
    m.setField("tests", ["commands"], ["pest"]);
    m.setField("tests", ["timeout"], "5m");
    expect(m.changeType("tests", "manual_approval")).toEqual(["commands"]);
    expect(m.byId.value.get("tests")!.raw).toEqual({ id: "tests", type: "manual_approval", name: "Unit tests", depends_on: ["install"], timeout: "5m" });
    expect(m.announcement.value).toEqual({ code: "retyped", id: "tests", type: "manual_approval", dropped: ["commands"] });
    m.undo();
    expect(m.byId.value.get("tests")!.raw.commands).toEqual(["pest"]);
    expect(m.changeType("tests", "test")).toEqual([]);
  });

  it("applies the engine's fixes as one undo step each, refusing ones that no longer fit", () => {
    expect(segments("/stages/0/a~1b/c~0d")).toEqual(["stages", "0", "a/b", "c~d"]);
    const doc = { secrets: [{ name: "A" }], stages: [{ id: "x", timout: "5m", type: "test" }] };
    expect(applyTo(doc, { kind: "add", pointer: "/secrets/-", value: { name: "B" } })).toMatchObject({ secrets: [{ name: "A" }, { name: "B" }] });
    expect(applyTo({ stages: [] }, { kind: "add", pointer: "/secrets", value: [{ name: "B" }] })).toEqual({ stages: [], secrets: [{ name: "B" }] });
    // A rename keeps the field's place.
    expect(Object.keys((applyTo(doc, { kind: "rename", pointer: "/stages/0/timout", to: "timeout" }) as typeof doc).stages[0]!)).toEqual(["id", "timeout", "type"]);
    expect(applyTo(doc, { kind: "replace", pointer: "/stages/0/type", value: "custom" })).toMatchObject({ stages: [{ type: "custom" }] });
    expect(applyTo(doc, { kind: "replace", pointer: "/stages/0/nope", value: 1 })).toBeNull();
    expect(applyTo(doc, { kind: "rename", pointer: "/stages/0/gone", to: "x" })).toBeNull();
    expect(applyTo(doc, { kind: "move_to_secrets", pointer: "/stages/0", value: 1 })).toBeNull();
    expect(applyTo(doc, { kind: "add", pointer: "/stages/9/x", value: 1 })).toBeNull();
    expect(doc.stages[0]).toHaveProperty("timout");

    const m = model();
    m.setField("tests", ["timeout"], "5m");
    expect(m.applyFix({ kind: "rename", pointer: "/stages/2/timeout", to: "time" }, "S:additionalProperties")).toBe(true);
    expect(m.byId.value.get("tests")!.raw).toHaveProperty("time", "5m");
    expect(m.announcement.value).toEqual({ code: "fixed", rule: "S:additionalProperties" });
    m.undo();
    expect(m.byId.value.get("tests")!.raw).toHaveProperty("timeout", "5m");
    expect(m.applyFix({ kind: "rename", pointer: "/stages/2/gone", to: "x" }, "S")).toBe(false);
  });

  it("keeps each project's draft for the session", async () => {
    const { draftFor, forgetDrafts } = await import("@/components/pipeline/model");
    forgetDrafts();
    const a = draftFor("p1");
    expect(draftFor("p1")).toBe(a);
    expect(draftFor("p2")).not.toBe(a);
    a.load(PIPELINE, null, autoLayout);
    expect(a.sameBase(structuredClone(PIPELINE))).toBe(true);
    expect(a.sameBase({ ...PIPELINE, name: "x" })).toBe(false);
    forgetDrafts();
  });
});

describe("what the graph may draw", () => {
  it("draws every existing edge, and checks only connections being dragged", () => {
    const m = model();
    // Each existing edge, as Vue Flow passes it back: with its id. Without the id they'd all be
    // refused as duplicates and the graph would draw no connections at all.
    expect(m.edges.value.length).toBeGreaterThan(0);
    for (const e of m.edges.value) {
      expect(mayConnect(m, e)).toBe(true);
      expect(mayConnect(m, { source: e.source, target: e.target })).toBe(false);
    }
    // A dragged connection that would loop back is refused.
    const [first] = m.edges.value;
    expect(mayConnect(m, { source: first!.target, target: first!.source })).toBe(false);
  });
});
