// Plain JavaScript outside src/, since it uses Node's APIs, which the page's types don't have.
// The desktop window runs with Tauri's freezePrototype: Object.prototype is frozen before the
// page loads. A library that assigns inherited properties such as `constructor` or `toString`
// then throws while loading; d3-color (inside Vue Flow) did, and the pipeline graph never
// showed (patched: patches/d3-color@3.1.1.patch). This loads the graph's libraries the same
// way, in a fresh Node process, so an update that breaks again fails here.
import { execFileSync } from "node:child_process";
import { describe, expect, it } from "vitest";

// Vitest runs from apps/desktop, where the graph's libraries resolve.
const desktop = process.cwd();

function loadFrozen(specifier) {
  const code = `
    Object.freeze(Object.prototype);
    try {
      await import(${JSON.stringify(specifier)});
      console.log("loaded");
    } catch (e) {
      console.log("failed: " + e.message);
    }
  `;
  return execFileSync(process.execPath, ["--input-type=module", "-e", code], {
    cwd: desktop,
    encoding: "utf8",
  }).trim();
}

describe("the graph's libraries under a frozen Object.prototype", () => {
  it("loads Vue Flow (with d3-color, d3-zoom and the rest)", () => {
    expect(loadFrozen("@xyflow/vue")).toBe("loaded");
  });

  it("would catch a library that assigns an inherited property", () => {
    // What unpatched d3-color does while loading.
    const code = `
      Object.freeze(Object.prototype);
      try {
        "use strict";
        const p = {};
        (function () { "use strict"; p.constructor = function C() {}; })();
        console.log("loaded");
      } catch (e) {
        console.log("failed: " + e.message);
      }
    `;
    const out = execFileSync(process.execPath, ["--input-type=module", "-e", code], { encoding: "utf8" }).trim();
    expect(out).toMatch(/^failed: /);
  });
});
