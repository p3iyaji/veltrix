// The pipeline editor's model, layout and keys (UX §12.3; spike S7; E21-01): stages from a
// pipeline.json that may not be valid, DAG layers, layer-aware navigation, layout once (the
// file's positions, else automatic), Tidy up, and one key handler.
import { describe, expect, it, vi } from "vitest";
import { handleKey } from "@/components/pipeline/keyboard";
import { autoLayout, NODE_WIDTH } from "@/components/pipeline/layout";
import { layersOf, stagesOf, usePipelineModel } from "@/components/pipeline/model";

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
    expect(m.announcement.value).toBe("Unit tests");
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
    const actions = { inspect: (id: string) => { open = true; inspect(id); }, close: () => { const was = open; open = false; return was; } };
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
    expect(handleKey(key("a"), m, actions)).toBe(false);
  });
});
