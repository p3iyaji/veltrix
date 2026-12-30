// The Runs tab (UX S-09; E22-01) and Run pipeline (E23-01; owner decisions 2026-12-19): the
// project's runs newest first with their status, trigger, commit, branch and duration;
// filters; older pages; live updates from the project's topic; starting a run from the tab,
// the Pipeline tab and the command palette.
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
const { forgetDrafts } = await import("@/components/pipeline/model");

const mounted: { unmount(): void }[] = [];
const MINE = "0190f6a0-0000-7000-8000-00000000ws01";
let router: Router;

type Run = { run_id: string; number: number; trigger: string; branch: string | null; commit: string; pipeline_name: string; state: string; created_at: string; started_at: string | null; finished_at: string | null; release: string | null };
let runs: Run[];
function run(number: number, state: string, extra: Partial<Run> = {}): Run {
  return {
    run_id: `0190f6a0-0000-7000-8000-0000000run${String(number).padStart(2, "0")}`,
    number, trigger: "manual", branch: "main", commit: `${number}`.repeat(40).slice(0, 40), pipeline_name: "Laravel", state,
    created_at: "2026-12-19T10:00:00.000Z", started_at: "2026-12-19T10:00:00.000Z", finished_at: state === "running" ? null : "2026-12-19T10:01:05.000Z",
    release: null, ...extra,
  };
}

beforeEach(() => {
  forgetDrafts();
  fake = createFakeEngine();
  toasts.success.mockReset();
  runs = [run(3, "running"), run(2, "failed", { branch: "feature/x", trigger: "schedule" }), run(1, "succeeded")];
  fake.answers["pipeline.run.list"] = (input: { states?: string[]; branch?: string; trigger?: string; before?: number; limit?: number }) => {
    const all = runs.filter(
      (r) =>
        (!input.states || input.states.includes(r.state)) &&
        (!input.branch || r.branch === input.branch) &&
        (!input.trigger || r.trigger === input.trigger) &&
        (!input.before || r.number < input.before),
    );
    const limit = input.limit ?? 2;
    return { runs: all.slice(0, limit), next_before: all.length > limit ? all[limit - 1]!.number : null };
  };
  fake.answers["pipeline.run.start"] = () => {
    const r = run(4, "queued", { started_at: null, finished_at: null });
    runs.unshift(r);
    return { job_id: r.run_id, run_id: r.run_id, number: 4, state: "queued", stream: `run/${r.run_id}`, skipped: false, active_run: null, cancelled: [] };
  };
  fake.answers["pipeline.get"] = () => ({ state: "present", pipeline: { schema_version: 1, name: "x", stages: [] }, layout: null, layout_note: null, findings: [] });
  fake.answers["secret.list"] = () => ({ secrets: [] });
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
const numbers = () => $$("[data-run]").map((r) => Number(r.dataset.run));

describe("the Runs tab", () => {
  it("lists the project's runs, newest first, with status, trigger, commit, branch and duration", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}`);
    $<HTMLAnchorElement>("[data-tab=project-runs]")!.click();
    await settled();
    expect(router.currentRoute.value.name).toBe("project-runs");
    expect(numbers()).toEqual([3, 2]);
    const row = text("[data-run='2']")!;
    expect(row).toContain("Failed");
    expect(row).toContain("Schedule");
    expect(row).toContain("feature/x");
    expect(row).toContain("1m05");
    expect($<HTMLAnchorElement>("[data-run='3'] a")!.getAttribute("href")).toBe(`/projects/${id}/runs/3`);
    // Older pages.
    await click("[data-action=more-runs]");
    expect(numbers()).toEqual([3, 2, 1]);
    expect($("[data-action=more-runs]")).toBeNull();
    // The project has uncommitted changes: the run won't include them.
    expect(text("[data-section=uncommitted]")).toBe("The run uses the last commit, without your 2 uncommitted changes.");
    const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
  });

  it("filters by status, trigger and branch", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/runs`);
    const choose = async (sel: string, value: string) => {
      const el = $<HTMLSelectElement | HTMLInputElement>(sel)!;
      el.value = value;
      el.dispatchEvent(new Event(el.tagName === "SELECT" ? "change" : "input"));
      el.dispatchEvent(new Event("change"));
      await settled();
    };
    await choose("[data-filter=status]", "failed");
    expect(numbers()).toEqual([2]);
    expect(fake.calls.filter((c) => c.method === "pipeline.run.list").at(-1)!.input).toEqual({ states: ["failed", "interrupted"] });
    await choose("[data-filter=status]", "");
    await choose("[data-filter=trigger]", "schedule");
    expect(numbers()).toEqual([2]);
    await choose("[data-filter=trigger]", "");
    await choose("[data-filter=branch]", "main");
    expect(numbers()).toEqual([3, 1]);
    await choose("[data-filter=branch]", "nope");
    expect(text("[data-section=empty]")).toBe("No runs match these filters.");
  });

  it("cancels a running run from its row", async () => {
    fake.answers["job.cancel"] = () => ({ state: "cancelling" });
    const id = project("/work/shop");
    await open(`/projects/${id}/runs`);
    expect($("[data-run='2'] [data-action=cancel-run]")).toBeNull();
    await click("[data-run='3'] [data-action=cancel-run]");
    expect(text("[data-section=cancel-confirm]")).toContain("Cancel run #3?");
    await click("[data-section=cancel-confirm] [data-action=confirm]");
    expect(fake.calls.filter((c) => c.method === "job.cancel").at(-1)!.input).toEqual({ job_id: runs.find((r) => r.number === 3)!.run_id });
    expect($("[data-section=cancel-confirm]")).toBeNull();
  });

  it("starts a run and follows the project's runs live", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/runs`);
    await click("[data-action=run-pipeline]");
    expect(fake.calls.filter((c) => c.method === "pipeline.run.start").at(-1)).toMatchObject({ input: {}, meta: { project_id: id } });
    expect(toasts.success).toHaveBeenCalledWith("Run #4 started.");
    expect(numbers()[0]).toBe(4);
    // A state change elsewhere shows up without a refresh.
    runs[0] = { ...runs[0]!, state: "succeeded", finished_at: "2026-12-19T10:02:00.000Z" };
    fake.emit(`project/${id}`, "run", { run_id: runs[0]!.run_id, number: 4, state: "succeeded" });
    await new Promise((r) => setTimeout(r, 600));
    await settled();
    expect(text("[data-run='4']")).toContain("Succeeded");
  });

  it("says when there are no runs yet, and when a run was skipped", async () => {
    runs = [];
    fake.answers["pipeline.run.start"] = () => ({ job_id: "j", run_id: null, number: null, state: "skipped", stream: "job/j", skipped: true, active_run: null, cancelled: [] });
    const id = project("/work/shop");
    await open(`/projects/${id}/runs`);
    expect(text("[data-section=empty]")).toBe("No runs yet. Run pipeline starts one.");
    await click("[data-action=run-pipeline]");
    expect(toasts.success).not.toHaveBeenCalled();
  });

  it("starts a run from the Pipeline tab and from the command palette", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/pipeline`);
    await click("[data-section=toolbar] [data-action=run-pipeline]");
    expect(router.currentRoute.value.name).toBe("project-runs");
    expect(fake.calls.filter((c) => c.method === "pipeline.run.start")).toHaveLength(1);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true }));
    await settled();
    const item = [...document.querySelectorAll<HTMLElement>("[role=option]")].find((o) => o.textContent?.includes("Run the pipeline"));
    expect(item).toBeDefined();
    item!.click();
    await settled();
    expect(fake.calls.filter((c) => c.method === "pipeline.run.start")).toHaveLength(2);
  });
});

describe("a run's page", () => {
  const PIPE = {
    schema_version: 1,
    name: "Laravel",
    stages: [
      { id: "install", type: "dependency_install" },
      { id: "tests", name: "Unit tests", type: "test", depends_on: ["install"] },
      { id: "approve", name: "Ship it", type: "manual_approval", depends_on: ["tests"] },
      { id: "deploy", type: "deployment", depends_on: ["approve"] },
    ],
  };
  type Detail = { run: Record<string, unknown>; pipeline: unknown; stages: Record<string, unknown>[]; tests: { reports: unknown[]; previous: unknown } };
  let detail: Detail;
  const stage = (id: string, name: string, type: string, state: string, extra: Record<string, unknown> = {}) => ({
    id, name, type, depends_on: [], state, reason: null, job_id: null, started_at: null, finished_at: null, exit_code: null, summary: null, ...extra,
  });
  beforeEach(() => {
    detail = {
      run: {
        run_id: run(7, "x").run_id, number: 7, state: "failed", reason: "PIPELINE_RUN_FAILED", trigger: "manual", branch: "main",
        commit: "a".repeat(40), config_hash: "h1", pipeline_name: "Laravel", created_at: "2026-12-19T10:00:00.000Z",
        started_at: "2026-12-19T10:00:00.000Z", finished_at: "2026-12-19T10:01:05.000Z",
        release: { release_id: "r", rid: "20261219-100105-3f2a91bc", digest: "sha256:3f2a91bc", smoke_test: "passed", platform: "linux/amd64" },
        message: "The run failed: tests didn't pass.",
      },
      pipeline: PIPE,
      stages: [
        stage("install", "install", "dependency_install", "succeeded", { job_id: "j1", started_at: "2026-12-19T10:00:00.000Z", finished_at: "2026-12-19T10:00:20.000Z", exit_code: 0 }),
        stage("tests", "Unit tests", "test", "failed", { job_id: "j2", started_at: "2026-12-19T10:00:20.000Z", finished_at: "2026-12-19T10:01:00.000Z", exit_code: 1, summary: "1 passed · 1 failed · 1s", reason: "tests exited with 1: 1 passed · 1 failed · 1s." }),
        stage("approve", "Ship it", "manual_approval", "skipped", { reason: "an earlier stage failed" }),
        stage("deploy", "deploy", "deployment", "skipped", { reason: "an earlier stage failed" }),
      ],
      tests: { reports: [], previous: null },
    };
    fake.answers["pipeline.run.get"] = (input: { number?: number }) => {
      if (input.number !== 7) {
        throw new (class extends Error {})("nope");
      }
      // A fresh copy each time, as the engine's answers are.
      return structuredClone(detail);
    };
    fake.answers["pipeline.gate.list"] = () => ({ gates: [] });
    fake.answers["pipeline.gate.approve"] = () => ({ approval_id: "a", decision: "approved", decided_at: "t" });
    fake.answers["pipeline.gate.reject"] = () => ({ approval_id: "a", decision: "rejected", decided_at: "t" });
  });

  it("shows the run, its release and its stages, from the Runs tab", async () => {
    runs = [run(7, "failed")];
    const id = project("/work/shop");
    await open(`/projects/${id}/runs`);
    $<HTMLAnchorElement>("[data-run='7'] a")!.click();
    await settled();
    expect(router.currentRoute.value.name).toBe("project-run");
    expect(text("#run-title")).toBe("Run #7: Laravel");
    expect(text("[data-run-state]")).toBe("Failed");
    expect(text("[data-run-duration]")).toBe("1m05");
    expect(text("[data-run-release]")).toContain("20261219-100105-3f2a91bc");
    expect(text("[data-run-message]")).toBe("The run failed: tests didn't pass.");
    expect($("[data-running-now]")).toBeNull();
    // The graph, view only, with each stage's state.
    expect($$("[data-node]").map((n) => n.dataset.node)).toEqual(["install", "tests", "approve", "deploy"]);
    expect(text("[data-node=tests] [data-node-state]")).toBe("Failed");
    // The list, with durations, exit codes, summaries, reasons and logs.
    await click("[data-action=view-list]");
    const tests = text("[data-stage=tests]")!;
    expect(tests).toContain("40s");
    expect(tests).toContain("exit 1");
    expect(text("[data-stage=tests] [data-stage-summary]")).toBe("1 passed · 1 failed · 1s");
    expect(text("[data-stage=deploy] [data-stage-reason]")).toBe("an earlier stage failed");
    expect($("[data-stage=deploy] [data-action=open-log]")).toBeNull();
    // Show log: the stage's log in the viewer, in full since it failed (E22-03).
    fake.answers["logs.read"] = (input: { job_id: string }) => ({
      lines: input.job_id === "j2" ? [{ seq: 1, ts: "t", stream: "stderr", step: "tests", line: "1 failed" }] : [],
      next_seq: null,
      truncated: false,
    });
    await click("[data-stage=tests] [data-action=open-log]");
    expect(text("#run-log")).toBe("Log of Unit tests");
    expect($("[data-section=stage-log] [data-action=log-full]")!.getAttribute("aria-pressed")).toBe("true");
    expect(text("[data-section=stage-log] [data-log-line='0']")).toBe("tests 1 failed");
    const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
    await click("[data-action=back-to-runs]");
    expect(router.currentRoute.value.name).toBe("project-runs");
  });

  it("shows the banner when the run is held for a configuration review", async () => {
    detail.run = { ...detail.run, state: "waiting_approval", reason: "config_review", finished_at: null, release: null, message: null };
    detail.stages = detail.stages.map((s) => ({ ...s, state: "pending", reason: null, job_id: null, started_at: null, finished_at: null, exit_code: null, summary: null }));
    const id = project("/work/shop");
    await open(`/projects/${id}/runs/7`);
    expect(text("[data-section=held]")).toContain("security-sensitive changes to review");
    expect($<HTMLAnchorElement>("[data-action=review-config]")!.getAttribute("href")).toBe(`/projects/${id}/config-review`);
    expect(text("[data-node=deploy] [data-node-state]")).toBe("Waiting to start");
  });

  it("approves or rejects a gate waiting in the run, and follows the run live", async () => {
    detail.run = { ...detail.run, state: "waiting_approval", reason: "pipeline_gate", finished_at: null, release: null, message: null };
    detail.stages = [
      stage("install", "install", "dependency_install", "succeeded", { job_id: "j1", exit_code: 0 }),
      stage("tests", "Unit tests", "test", "succeeded", { job_id: "j2", exit_code: 0 }),
      stage("approve", "Ship it", "manual_approval", "waiting_approval", { job_id: "j3" }),
      stage("deploy", "deploy", "deployment", "pending"),
    ];
    fake.answers["pipeline.gate.list"] = () => ({
      gates: [
        { approval_id: "a", gate_job_id: "j3", run_id: detail.run.run_id, run_number: 7, stage_id: "approve", stage_name: "Ship it",
          instructions: "Check staging first.", self_approval: "allowed_when_solo", commit: "a".repeat(40), ref: "main",
          requested_at: "2026-12-19T10:01:00.000Z", expires_at: "2026-12-20T10:01:00.000Z" },
        { approval_id: "b", gate_job_id: "x", run_id: "another-run", run_number: 6, stage_id: "approve", stage_name: "Other",
          instructions: null, self_approval: "allowed_when_solo", commit: "b".repeat(40), ref: "main",
          requested_at: "t", expires_at: null },
      ],
    });
    const id = project("/work/shop");
    await open(`/projects/${id}/runs/7`);
    expect($$("[data-gate]")).toHaveLength(1);
    expect(text("[data-gate=approve]")).toContain("Ship it is waiting for approval");
    expect(text("[data-gate=approve]")).toContain("Check staging first.");
    detail.run = { ...detail.run, state: "running", reason: null };
    detail.stages = detail.stages.map((s) => (s.id === "approve" ? { ...s, state: "succeeded" } : s.id === "deploy" ? { ...s, state: "running" } : s));
    await click("[data-gate=approve] [data-action=approve-gate]");
    expect(fake.calls.filter((c) => c.method === "pipeline.gate.approve").at(-1)).toMatchObject({ input: { run_id: detail.run.run_id, stage_id: "approve" }, meta: { project_id: id } });
    expect($$("[data-gate]")).toHaveLength(0);
    expect(text("[data-node=approve] [data-node-state]")).toBe("Succeeded");

    // Live: the run's topic says it changed.
    detail.run = { ...detail.run, state: "succeeded", finished_at: "2026-12-19T10:05:00.000Z" };
    fake.emit(`run/${detail.run.run_id}`, "state", { state: "succeeded" });
    await settled();
    expect(text("[data-run-state]")).toBe("Succeeded");
  });

  it("shows the test results, compared with the previous run, and finds a failure in the log", async () => {
    const junit = (failed: { name: string; class?: string; message?: string }[], passed: number) => ({
      tests: passed + failed.length, passed, failures: failed.length, errors: 0, skipped: 1, assertions: 40, duration_ms: 65_000,
      failed: failed.map((f) => ({ kind: "failure", class: f.class ?? null, message: f.message ?? null, name: f.name })), file: "reports/junit.xml",
    });
    const coverage = (pct: number) => ({ format: "lcov", lines_covered: 842, lines_total: 1000, branches_covered: null, branches_total: null, lines_percent: pct, branches_percent: null, file: "reports/lcov.info", text: `Lines ${pct}% (842 of 1,000)` });
    detail.tests = {
      reports: [
        { stage_id: "tests", kind: "junit", summary: junit([{ name: "orders are paid", class: "OrderTest", message: "expected 200, got 500" }, { name: "login works", class: "AuthTest" }], 10) },
        { stage_id: "tests", kind: "coverage", summary: coverage(84.2) },
      ],
      previous: {
        run_id: "p", number: 6, state: "failed",
        reports: [
          { stage_id: "tests", kind: "junit", summary: junit([{ name: "login works", class: "AuthTest" }, { name: "cart totals", class: "CartTest" }], 10) },
          { stage_id: "tests", kind: "coverage", summary: coverage(82.9) },
        ],
      },
    };
    fake.answers["logs.read"] = () => ({
      lines: [
        { seq: 1, ts: "t", stream: "stdout", step: "tests", line: "PASS cart totals" },
        { seq: 1, ts: "t", stream: "stdout", step: "tests", line: "FAIL orders are paid" },
      ],
      next_seq: null,
      truncated: false,
    });
    const id = project("/work/shop");
    await open(`/projects/${id}/runs/7`);
    expect(text("[data-tests-totals]")).toBe("In all: 10 passed · 2 failed · 1 skipped");
    expect(text("[data-tests-compared]")).toBe("Compared with run #6.");
    expect(text("[data-tests-stage=tests] [data-tests-junit]")).toBe("10 passed · 2 failed · 1 skipped · 40 assertions · 1m05");
    expect(text("[data-tests-stage=tests] [data-tests-coverage]")).toBe("Lines 84.2% (842 of 1,000) (+1.3 since the last run)");
    // New and still failing; fixed since the last run.
    expect($$("[data-failed-test]").map((f) => [f.dataset.failedTest, f.querySelector("[data-new-failure]") !== null])).toEqual([
      ["orders are paid", true],
      ["login works", false],
    ]);
    expect(text("[data-failed-test='orders are paid']")).toContain("OrderTest › orders are paid");
    expect(text("[data-failed-test='orders are paid']")).toContain("expected 200, got 500");
    expect($$("[data-fixed-test]").map((f) => f.dataset.fixedTest)).toEqual(["cart totals"]);
    // Show in log: the stage's log, every line, searched for the test.
    await click("[data-failed-test='orders are paid'] [data-action=show-in-log]");
    expect(text("#run-log")).toBe("Log of Unit tests");
    expect($<HTMLInputElement>("[data-section=stage-log] [data-log-search]")!.value).toBe("orders are paid");
    expect($("[data-section=stage-log] [data-action=log-full]")!.getAttribute("aria-pressed")).toBe("true");
    expect($("[data-section=stage-log] [data-current=true]")!.textContent).toContain("FAIL orders are paid");
    const r = await axe.run($("main") ?? document.body, { rules: { "color-contrast": { enabled: false } } });
    expect(r.violations.map((x) => `${x.id}: ${x.nodes.map((n) => n.target).join(", ")}`)).toEqual([]);
  });

  it("says which stages are running, and gives the graph a height to fill", async () => {
    detail.run = { ...detail.run, state: "running", reason: null, finished_at: null, release: null, message: null };
    detail.stages = [
      stage("install", "install", "dependency_install", "succeeded", { job_id: "j1", exit_code: 0 }),
      stage("tests", "Unit tests", "test", "running", { job_id: "j2", started_at: "2026-12-19T10:00:20.000Z" }),
      stage("approve", "Ship it", "manual_approval", "pending"),
      stage("deploy", "deploy", "deployment", "pending"),
    ];
    const id = project("/work/shop");
    await open(`/projects/${id}/runs/7`);
    expect(text("[data-running-now]")).toBe("Running: Unit tests");
    expect(text("[data-node=tests] [data-node-state]")).toBe("Running");
    // A box with only a minimum height leaves the graph none to fill, and it shows nothing.
    const box = $("[data-section=run-graph]")!;
    expect(box.classList.contains("h-96")).toBe(true);
  });

  it("cancels a run that's going, after an inline confirmation", async () => {
    detail.run = { ...detail.run, state: "running", reason: null, finished_at: null, release: null, message: null, rerun_of: null };
    fake.answers["job.cancel"] = () => ({ state: "cancelling" });
    const id = project("/work/shop");
    await open(`/projects/${id}/runs/7`);
    expect($("[data-action=rerun-all]")).toBeNull();
    await click("[data-action=cancel-run]");
    expect(text("[data-section=cancel-confirm]")).toContain("Cancel run #7? Stages that are running are stopped.");
    // Keep it running: nothing sent.
    await click("[data-section=cancel-confirm] [data-action=cancel]");
    expect(fake.calls.filter((c) => c.method === "job.cancel")).toHaveLength(0);
    expect($("[data-section=cancel-confirm]")).toBeNull();
    // Cancel it.
    await click("[data-action=cancel-run]");
    detail.run = { ...detail.run, state: "cancelling" };
    await click("[data-section=cancel-confirm] [data-action=confirm]");
    expect(fake.calls.filter((c) => c.method === "job.cancel").at(-1)!.input).toEqual({ job_id: detail.run.run_id });
    expect(text("[data-run-state]")).toBe("Cancelling");
  });

  it("re-runs failed stages or all of a finished run, and says what a re-run re-runs", async () => {
    detail.run = { ...detail.run, rerun_of: null };
    fake.answers["pipeline.run.rerun"] = (input: { only_failed: boolean }) => {
      const r = run(8, "queued");
      runs.unshift(r);
      return { job_id: r.run_id, run_id: r.run_id, number: 8, state: "queued", stream: "s", skipped: false, active_run: null, cancelled: [], stages: input.only_failed ? ["install", "tests"] : null };
    };
    const id = project("/work/shop");
    await open(`/projects/${id}/runs/7`);
    expect($("[data-action=cancel-run]")).toBeNull();
    // The re-run's page, once it exists.
    const first = detail;
    fake.answers["pipeline.run.get"] = (input: { number?: number }) => {
      if (input.number === 8) {
        return structuredClone({
          ...first,
          run: { ...first.run, number: 8, state: "running", trigger: "rerun", finished_at: null, release: null, message: null, rerun_of: { run_id: first.run.run_id, number: 7, only: ["install", "tests"] } },
          stages: first.stages.map((s) => (s.id === "approve" ? { ...s, state: "reused", reason: "passed in run #7" } : s)),
        });
      }
      return structuredClone(first);
    };
    await click("[data-action=rerun-failed]");
    expect(fake.calls.filter((c) => c.method === "pipeline.run.rerun").at(-1)).toMatchObject({ input: { run_id: first.run.run_id, only_failed: true }, meta: { project_id: id } });
    expect(router.currentRoute.value.params.number).toBe("8");
    expect(text("[data-rerun-of]")).toBe("Re-run of the failed stages of run #7");
    await click("[data-action=view-list]");
    expect(text("[data-stage=approve]")).toContain("Reused");
    expect(text("[data-stage=approve] [data-stage-reason]")).toBe("passed in run #7");
    // Re-run all from the first run.
    await router.push(`/projects/${id}/runs/7`);
    await settled();
    await click("[data-action=rerun-all]");
    expect(fake.calls.filter((c) => c.method === "pipeline.run.rerun").at(-1)!.input).toMatchObject({ only_failed: false });
  });

  it("offers Re-run all only when nothing failed", async () => {
    detail.run = { ...detail.run, state: "succeeded", rerun_of: null, message: null };
    detail.stages = detail.stages.map((s) => ({ ...s, state: "succeeded", reason: null }));
    const id = project("/work/shop");
    await open(`/projects/${id}/runs/7`);
    expect($("[data-action=rerun-failed]")).toBeNull();
    expect($("[data-action=rerun-all]")).not.toBeNull();
  });

  it("says when the run doesn't exist", async () => {
    const id = project("/work/shop");
    await open(`/projects/${id}/runs/99`);
    expect($("[data-section=run-header]")).toBeNull();
  });
});
