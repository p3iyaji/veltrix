// The Tauri CLI refuses to build when @tauri-apps/api or @tauri-apps/cli isn't on the same
// major.minor as the tauri crate ("Found version mismatched Tauri packages"). CI builds with
// Cargo, not `tauri build`, so a mismatch would only show up in the release workflow (E10-01):
// this test catches it on every pull request instead.
import { describe, expect, it } from "vitest";
import lock from "../../../../Cargo.lock?raw";
import pkg from "../../package.json";

const crate = /\[\[package\]\]\nname = "tauri"\nversion = "([^"]+)"/.exec(lock)?.[1];
const minor = (v: string | undefined) => v?.split(".").slice(0, 2).join(".");
const npm: Record<string, string | undefined> = { ...pkg.dependencies, ...pkg.devDependencies };

describe("Tauri versions", () => {
  it("finds the tauri crate in Cargo.lock", () => {
    expect(crate).toMatch(/^\d+\.\d+\.\d+/);
  });

  it.each(["@tauri-apps/api", "@tauri-apps/cli"])("%s is on the crate's major.minor", (name) => {
    expect(minor(npm[name]), `${name} ${npm[name]} vs tauri ${crate}`).toBe(minor(crate));
  });
});
