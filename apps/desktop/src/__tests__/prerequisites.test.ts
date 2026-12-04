import { describe, expect, it } from "vitest";
import { allPassed, gitRow, keychainRow, runtimeRow } from "../lib/prerequisites";
import { READY_GUIDE } from "./fakeEngine";

describe("prerequisite rows", () => {
  it("says what Git was found, or how to install or update it", () => {
    expect(gitRow(undefined).status).toBe("running");
    expect(gitRow({ state: "ready", version: "2.47.0" })).toMatchObject({ status: "passed", summary: "Git 2.47.0 found" });
    const missing = gitRow({ state: "unavailable", code: "GIT_NOT_INSTALLED", guidance: ["xcode_command_line_tools", "homebrew"] });
    expect(missing).toMatchObject({ status: "failed", summary: "Git isn't installed" });
    expect(missing.steps).toEqual([
      "Install Apple's Command Line Tools: run xcode-select --install in Terminal.",
      "Or, with Homebrew: brew install git.",
      "Then choose Check again.",
    ]);
    const old = gitRow({ state: "unavailable", code: "GIT_TOO_OLD", version: "2.20.1", guidance: ["package_manager"] });
    expect(old.summary).toBe("Git 2.20.1 is too old");
    expect(old.steps?.[0]).toMatch(/^Update Git with/);
  });

  it("follows runtime.guide", () => {
    expect(runtimeRow(undefined, false).status).toBe("running");
    expect(runtimeRow(READY_GUIDE as never, true)).toMatchObject({ status: "running", summary: "Checking what the runtime can do…" });
    expect(runtimeRow(READY_GUIDE as never, false)).toMatchObject({
      status: "passed",
      summary: "Docker Desktop 4.50.0 can run builds and tests",
    });
    const missing = runtimeRow(
      { ...READY_GUIDE, state: "missing", title: "No container runtime found", runtime: null, options: [{ id: "podman" }] } as never,
      false,
    );
    expect(missing).toMatchObject({ status: "failed", summary: "No container runtime found" });
    expect(missing.steps?.[0]).toMatch(/Install one of the runtimes below/);
    expect(runtimeRow({ ...READY_GUIDE, state: "unchecked" } as never, false).status).toBe("not_run");
  });

  it("reports the keychain from the vault state", () => {
    expect(keychainRow({ state: "ready", missing_values: 0 }).status).toBe("passed");
    expect(keychainRow({ state: "unavailable", code: "VAULT_KEYCHAIN_UNAVAILABLE" })).toMatchObject({
      status: "failed",
      summary: "The keychain isn't available",
    });
  });

  it("is ready only when everything passed", () => {
    const git = gitRow({ state: "ready", version: "2.47.0" });
    const keychain = keychainRow({ state: "ready" });
    expect(allPassed([git, runtimeRow(READY_GUIDE as never, false), keychain])).toBe(true);
    expect(allPassed([git, runtimeRow(undefined, false), keychain])).toBe(false);
  });
});
