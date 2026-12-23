import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createFakeEngine, job, settle, type FakeEngine } from "./fakeEngine";

let fake: FakeEngine;
vi.mock("@/ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../ipc", () => ({ get engine() { return fake.engine; } }));
vi.mock("../engine", () => ({ watchEngine: (cb: never) => fake.watchEngine(cb) }));

const { useEngineStore } = await import("../stores/engine");
const { useJobsStore } = await import("../stores/jobs");
const { useNotificationsStore } = await import("../stores/notifications");
const { useSettingsStore } = await import("../stores/settings");

async function started() {
  const engineStore = useEngineStore();
  const jobs = useJobsStore();
  const notifications = useNotificationsStore();
  jobs.start();
  notifications.start();
  await engineStore.start();
  fake.connect();
  await settle();
  return { engineStore, jobs, notifications };
}

const JOB = "0190f6a0-0000-7000-8000-000000000001";
const OTHER = "0190f6a0-0000-7000-8000-000000000002";

beforeEach(() => {
  fake = createFakeEngine();
  setActivePinia(createPinia());
});

describe("engine store", () => {
  it("goes from busy to ready, then follows runtime and lifecycle events", async () => {
    const engineStore = useEngineStore();
    await engineStore.start();
    fake.setStatus({ state: "connecting" });
    expect(engineStore.level).toBe("busy");
    fake.connect();
    await settle();
    expect(engineStore.level).toBe("ready");
    expect(engineStore.label).toBe("Engine ready");
    expect(engineStore.details?.runtime.product).toBe("Docker Desktop");

    fake.emit("engine", "runtime", { state: "unavailable", code: "RUNTIME_NOT_FOUND" });
    expect(engineStore.details?.runtime.state).toBe("unavailable");
    fake.emit("engine", "state", { state: "draining" });
    expect(engineStore.level).toBe("busy");
    expect(engineStore.label).toBe("Finishing jobs");
  });

  it("is down when the engine stopped or failed, and outside the desktop app", async () => {
    const engineStore = useEngineStore();
    await engineStore.start();
    fake.setStatus({ state: "stopped" });
    expect(engineStore.level).toBe("down");
    fake.setStatus({ state: "unavailable" });
    expect(engineStore.level).toBe("outside");
  });
});

describe("jobs store", () => {
  it("loads unfinished jobs on connect and follows job events", async () => {
    fake.answers["job.list"] = (input: { states: string[] }) => ({
      jobs: input.states.includes("running") ? [job(JOB, "running")] : [],
      next_before_job_id: null,
    });
    const { jobs, notifications } = await started();
    expect(fake.calls.find((c) => c.method === "job.list" && JSON.stringify(c.input).includes("running"))).toBeTruthy();
    expect(jobs.count).toBe(1);

    const event = (id: string, state: string, from: string | null, parent: string | null = null) =>
      fake.emit("engine", "job", { job_id: id, kind: "test.build", state, from, project_id: null, parent_id: parent });
    event(OTHER, "queued", null);
    expect(jobs.active.map((j) => j.job_id)).toEqual([OTHER, JOB]);
    event("0190f6a0-0000-7000-8000-00000000000c", "running", "queued", JOB); // a step: not counted
    expect(jobs.count).toBe(2);

    event(JOB, "succeeded", "running");
    expect(jobs.active.map((j) => j.job_id)).toEqual([OTHER]);
    expect(notifications.notices[0]).toMatchObject({ tone: "success", title: "test.build finished", jobId: JOB });
    event(OTHER, "failed", "queued");
    expect(notifications.notices[0]).toMatchObject({ tone: "danger", title: "test.build failed" });
    expect(notifications.unread).toBe(2);
  });

  it("reloads after the engine restarted (a new epoch) and on reconnect", async () => {
    const { jobs } = await started();
    const lists = () => fake.methods().filter((m) => m === "job.list").length;
    const before = lists();
    fake.emit("engine", "state", { state: "ready" }, "e1");
    fake.emit("engine", "state", { state: "ready" }, "e2");
    await settle();
    expect(lists()).toBe(before + 1);
    fake.setStatus({ state: "restarting", reason: "crashed" });
    await settle();
    fake.connect();
    await settle();
    expect(lists()).toBeGreaterThan(before + 1);
    expect(jobs.loaded).toBe(true);
  });
});

describe("notifications store", () => {
  it("lists interrupted jobs on connect and resumes or cancels them", async () => {
    fake.answers["job.list"] = (input: { states: string[] }) => ({
      jobs: input.states.includes("interrupted") ? [job(JOB, "interrupted"), job(OTHER, "interrupted")] : [],
      next_before_job_id: null,
    });
    fake.answers["job.resume"] = () => ({ state: "queued" });
    fake.answers["job.cancel"] = () => ({ state: "cancelled" });
    const { notifications } = await started();
    expect(notifications.notices.filter((n) => n.interrupted).map((n) => n.jobId).sort()).toEqual([JOB, OTHER].sort());

    await notifications.resume(JOB);
    const resume = fake.calls.find((c) => c.method === "job.resume")!;
    expect(resume.input).toEqual({ job_id: JOB });
    expect((resume.meta as { idempotency_key: string }).idempotency_key).toMatch(/^[0-9a-f-]{36}$/);
    await notifications.cancel(OTHER);
    expect(notifications.notices.filter((n) => n.interrupted)).toEqual([]);
  });

  it("sums up restart recovery", async () => {
    const { notifications } = await started();
    fake.emit("engine", "recovered", {
      interrupted_jobs: [JOB],
      interrupted_runs: [],
      failed_change_plans: [OTHER],
      requeued: 2,
      unscheduled: [],
    });
    expect(notifications.notices[0]).toMatchObject({
      tone: "warning",
      title: "VELTRIX recovered after a restart",
      body: "1 interrupted job is waiting for you; 1 server change plan stopped part-way; 2 waiting jobs will start again.",
    });
  });

  it("says when a schedule missed runs, and when one was caught up", async () => {
    const { notifications } = await started();
    const p = "0190f6a0-0000-7000-8000-0000000000p1";
    fake.emit("engine", "schedule_missed", { project_id: p, pipeline_name: "Shop", cron: "0 3 * * *", missed: 3, caught_up: false });
    expect(notifications.notices[0]).toMatchObject({
      tone: "warning",
      title: "Shop: 3 scheduled runs were missed",
      body: "The schedule 0 3 * * * was due while VELTRIX or the computer was off.",
      to: `/projects/${p}/runs`,
    });
    fake.emit("engine", "schedule_missed", { project_id: p, pipeline_name: "Shop", cron: "30 4 * * *", missed: 1, caught_up: true });
    expect(notifications.notices[0]).toMatchObject({
      title: "Shop: a scheduled run was missed",
      body: "The schedule 30 4 * * * was due while VELTRIX or the computer was off; one run was started now.",
    });
  });

  it("counts unread until read", async () => {
    const { notifications } = await started();
    notifications.add({ id: "a", tone: "info", title: "A" });
    notifications.add({ id: "a", tone: "info", title: "A again" });
    expect(notifications.notices).toHaveLength(1);
    expect(notifications.unread).toBe(1);
    notifications.markAllRead();
    expect(notifications.unread).toBe(0);
  });
});

describe("settings store", () => {
  it("loads on every connection and changes only what it names", async () => {
    const settings = useSettingsStore();
    settings.start();
    const { engineStore } = await started();
    expect(settings.settings).toMatchObject({ telemetry: false, mode: "guided", onboarding_completed: true, device_auth: true });
    expect(settings.needsOnboarding).toBe(false);

    await settings.update({ mode: "advanced" });
    expect(fake.calls.at(-1)).toMatchObject({ method: "settings.set", input: { values: { mode: "advanced" } } });
    expect(settings.mode).toBe("advanced");

    const loads = () => fake.methods().filter((m) => m === "settings.get").length;
    const before = loads();
    fake.setStatus({ state: "restarting", reason: "crashed" });
    await settle();
    fake.connect();
    await settle();
    expect(loads()).toBe(before + 1);
    expect(engineStore.connections).toBe(2);
  });

  it("needs onboarding only once it knows onboarding isn't finished", async () => {
    fake.settings.onboarding_completed = false;
    const settings = useSettingsStore();
    expect(settings.needsOnboarding).toBe(false);
    settings.start();
    await started();
    expect(settings.needsOnboarding).toBe(true);
  });
});
