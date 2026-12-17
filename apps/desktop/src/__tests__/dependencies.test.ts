// Dependencies (UX S-16; E19-05, owner decisions 2026-12-17): versions with their status and
// constraint sources, Level 1 and Level 2 reports, update proposals, Change version with the
// commit offer, and Test with… on the last commit.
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
const toasts = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
vi.mock("vue-sonner", async (real) => ({ ...(await real<object>()), toast: Object.assign(vi.fn(), toasts) }));

const { default: App } = await import("../App.vue");
const { createAppRouter } = await import("../router");

const mounted: { unmount(): void }[] = [];
const MINE = "0190f6a0-0000-7000-8000-00000000ws01";
const JOB = "0190f6a0-0000-7000-8000-0000000job01";
let router: Router;

const notFound = (code: string) =>
  new EngineError({ code: -32000, message: code, data: { code, message: code, retryable: false, explanation_id: "compat.report_not_found" } } as never);

function deps(proposals: unknown[] = []) {
  return {
    catalogue: { named: "2026.12.0", newest: "2026.12.1", named_installed: true },
    runtimes: [
      {
        id: "php", selected: "8.3", constraint: "^8.2", constraint_source: "composer.json", update_policy: "patch",
        line: "8.3", status: "security", eol: "2027-12-31", latest_patch: "8.3.28", in_catalogue: true,
        choices: [
          { version: "8.3", status: "security", eol: "2027-12-31", latest_patch: "8.3.28", recommended: false, allowed: true },
          { version: "8.4", status: "active", eol: "2028-12-31", latest_patch: "8.4.15", recommended: true, allowed: true },
          { version: "8.5", status: "preview", eol: null, latest_patch: "8.5.0", recommended: false, allowed: false },
        ],
      },
    ],
    services: [
      {
        name: "mysql", engine: "mysql", version: "8.0", role: "primary_database", managed: true, update_policy: "manual",
        line: "8.0", status: "eol", eol: "2026-04-30", latest_patch: "8.0", in_catalogue: true,
        choices: [
          { version: "8.0", status: "eol", eol: "2026-04-30", recommended: false, allowed: true, upgrade_in_place: true },
          { version: "8.4", status: "lts", eol: "2032-04-30", recommended: true, allowed: true, upgrade_in_place: true },
        ],
      },
      { name: "local", engine: "sqlite", version: "3", role: "database", managed: false, update_policy: "manual" },
    ],
    proposals,
  };
}

const PROPOSALS = [
  { kind: "catalogue", key: "catalogue_version", from: "2026.12.0", to: "2026.12.1", reason: "Newer images: PHP 8.3.27 → 8.3.28.", level2_recommended: false },
  { kind: "service", key: "mysql", from: "8.0", to: "8.4", reason: "MySQL 8.0 has reached end of life.", level2_recommended: true },
];

function report(level: 1 | 2, checks: { id: string; status: string; message: string }[], extra: Record<string, unknown> = {}) {
  const count = (s: string) => checks.filter((c) => c.status === s).length;
  return {
    id: `0190f6a0-0000-7000-8000-00000000rep${level}`, level, commit: level === 1 ? null : "a1b2c3d4e5f60718293a4b5c6d7e8f9011223344",
    catalogue_version: "2026.12.1", targets: { php: "8.3", mysql: "8.0" },
    summary: { passed: count("passed"), failed: count("failed"), warning: count("warning"), not_run: count("not_run"), unknown: count("unknown") },
    checks: checks.map((c) => ({ ...c, explanation_id: "compat.x" })),
    config_hash: "h", job_id: null, created_at: "2026-12-17T10:00:00.000Z", ...extra,
  };
}

const LEVEL1 = report(1, [
  { id: "L1-001", status: "passed", message: "PHP 8.3.28 satisfies ^8.2." },
  { id: "L1-009", status: "failed", message: "MySQL 8.0 (service mysql) has reached end of life." },
]);

beforeEach(() => {
  fake = createFakeEngine();
  toasts.success.mockReset();
  toasts.error.mockReset();
  fake.answers["dependencies.get"] = () => deps(PROPOSALS);
  fake.answers["compat.check"] = () => ({ report: LEVEL1 });
  fake.answers["compat.report.get"] = () => {
    throw notFound("COMPAT_REPORT_NOT_FOUND");
  };
  fake.answers["dependencies.set"] = () => ({ path: ".veltrix/dependencies.json", changed: true, catalogue_moved: false, catalogue_version: "2026.12.0" });
  fake.answers["compat.test"] = () => ({ job_id: JOB, state: "queued", stream: `job/${JOB}` });
});

afterEach(() => {
  for (const w of mounted.splice(0)) w.unmount();
  document.body.innerHTML = "";
  delete document.documentElement.dataset.mode;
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
const text = (sel: string) => $(sel)?.textContent?.replace(/\s+/g, " ").trim();
const calls = (method: string) => fake.calls.filter((c) => c.method === method);
const click = async (sel: string) => {
  $<HTMLButtonElement>(sel)!.click();
  await settled();
};

describe("the Dependencies screen", () => {
  it("is a tab of the project, with versions, their status and where constraints come from", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}`);
    $<HTMLAnchorElement>("[data-tab=project-dependencies]")!.click();
    await settled();
    expect(router.currentRoute.value.name).toBe("project-dependencies");
    expect(text("[data-section=catalogue]")).toBe("Catalogue 2026.12.0 in use; 2026.12.1 is the newest installed.");
    const php = text("[data-row='runtime:php']");
    expect(php).toContain("PHP 8.3");
    expect(php).toContain("Constraint ^8.2 from composer.json");
    expect($("[data-row='runtime:php'] [data-status]")!.dataset.status).toBe("passed");
    expect(text("[data-row='service:mysql'] [data-status]")).toBe("End of life");
    expect($("[data-row='service:local'] [data-action=edit]")).toBeNull();
    // Level 1 on the folder: only problems at first.
    expect(text("[data-section=level1]")).toContain("1 passed, 1 failed, 0 warnings, 0 not run");
    expect(text("[data-section=level1]")).toContain("includes uncommitted changes");
    expect($("[data-check=L1-001]")).toBeNull();
    expect(text("[data-check=L1-009]")).toContain("MySQL 8.0 (service mysql) has reached end of life.");
    await click("[data-action=all-checks-1]");
    expect($("[data-check=L1-001]")).not.toBeNull();
    expect(text("[data-level2=none]")).toBe("Not tested in containers yet.");
    expect(calls("compat.check").at(-1)?.meta).toMatchObject({ project_id: id });
  });

  it("changes a version and offers the commit", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/dependencies`);
    await click("[data-row='runtime:php'] [data-action=edit]");
    const radios = [...document.querySelectorAll<HTMLButtonElement>("[data-row='runtime:php'] [role=radio]")];
    expect(radios.map((r) => r.disabled)).toEqual([false, false, true]);
    expect(text("[data-row='runtime:php'] [data-section=picker]")).toContain("The app's constraint excludes it");
    radios[1]!.click();
    await settled();
    await click("[data-row='runtime:php'] [data-action=use-version]");
    expect(calls("dependencies.set").at(-1)).toMatchObject({ input: { runtimes: { php: "8.4" } }, meta: { project_id: id } });
    expect(toasts.success).toHaveBeenCalledWith("Saved .veltrix/dependencies.json.");
    expect($<HTMLInputElement>("#deps-commit-message")!.value).toBe("Update dependency versions");
    await click("[data-action=commit]");
    expect(fake.commits[id]?.at(-1)).toMatchObject({ message: "Update dependency versions", paths: [".veltrix/dependencies.json"] });
    expect($("[data-section=commit]")).toBeNull();
  });

  it("accepts a proposal, and tests one in containers first", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/dependencies`);
    expect(text("[data-proposal='catalogue:catalogue_version']")).toContain("Catalogue: 2026.12.0 → 2026.12.1");
    expect($("[data-proposal='catalogue:catalogue_version'] [data-action=proposal-test]")).toBeNull();
    await click("[data-proposal='catalogue:catalogue_version'] [data-action=proposal-accept]");
    expect(calls("dependencies.set").at(-1)?.input).toEqual({ catalogue_version: "2026.12.1" });
    expect($<HTMLInputElement>("#deps-commit-message")!.value).toBe("Use catalogue 2026.12.1");

    // Test with… the MySQL upgrade: Level 2 on the last commit, nothing written.
    const writes = calls("dependencies.set").length;
    await click("[data-proposal='service:mysql'] [data-action=proposal-test]");
    expect(calls("compat.test").at(-1)).toMatchObject({ input: { targets: { mysql: "8.4" } }, meta: { project_id: id } });
    expect(calls("dependencies.set").length).toBe(writes);
    expect(text("[data-level2=running]")).toContain("Testing in containers");
    const result = report(2, [
      { id: "L2-install", status: "passed", message: "Installed." },
      { id: "L2-tests", status: "failed", message: "Tests failed at the target versions: tests." },
    ], { targets: { php: "8.3", mysql: "8.4" }, cached: false, limits: ["Passing tests prove only what the tests cover."] });
    fake.answers["job.get"] = () => ({ job: { job_id: JOB, kind: "compat.level2", state: "succeeded", finished_at: "t", result } });
    fake.emit(`job/${JOB}`, "state", { state: "succeeded" });
    await settled();
    expect($("[data-level2=running]")).toBeNull();
    expect(text("[data-section=level2]")).toContain("PHP 8.3, mysql 8.4 at a1b2c3d");
    expect(text("[data-check=L2-tests]")).toContain("Tests failed at the target versions");
    expect(text("[data-level2=limits]")).toContain("Passing tests prove only what the tests cover.");
  });

  it("tests a version without saving it, and checks for updates on demand", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/dependencies`);
    await click("[data-row='service:mysql'] [data-action=edit]");
    [...document.querySelectorAll<HTMLButtonElement>("[data-row='service:mysql'] [role=radio]")][1]!.click();
    await settled();
    await click("[data-row='service:mysql'] [data-action=test-version]");
    expect(calls("compat.test").at(-1)?.input).toEqual({ targets: { mysql: "8.4" } });
    expect(calls("dependencies.set")).toHaveLength(0);
    await click("[data-action=check-updates]");
    expect(calls("dependencies.get").at(-1)?.input).toEqual({ check: true });
  });

  it("explains when the project isn't set up yet", async () => {
    const id = project("/work/shop");
    fake.answers["dependencies.get"] = () => {
      throw new EngineError({ code: -32000, message: "no file", data: { code: "COMPAT_NOT_CONFIGURED", message: "no file", retryable: false, explanation_id: "compat.not_configured" } } as never);
    };
    await open(`/projects/${id}/dependencies`);
    expect(document.body.textContent).toContain("The project's versions aren't set up yet");
  });
});

it("has no axe violations", async () => {
  const id = project("/work/shop");
  await open(`/projects/${id}/dependencies`);
  await click("[data-row='runtime:php'] [data-action=edit]");
  expect((await axe.run(document.body, { rules: { "color-contrast": { enabled: false } } })).violations.map((v) => v.id)).toEqual([]);
});
