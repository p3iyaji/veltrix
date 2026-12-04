// A fake engine client and core status for shell and store tests: answers calls from a table,
// records them, and lets the test send events and change the core's status.
import type { Event } from "@veltrix/ipc-types";
import type { EngineStatus } from "../engine";

type Handler = (e: Event) => void;

/** runtime.guide when Docker Desktop is checked and usable. */
export const READY_GUIDE = {
  state: "ready",
  title: "Docker Desktop is ready",
  explanation: "Builds and tests can run.",
  runtime: { product: "Docker Desktop", version: "4.50.0", source: "Docker Desktop" },
  options: [],
  fixes: [],
};

export function createFakeEngine() {
  const settings: Record<string, unknown> = {
    telemetry: false,
    mode: "guided",
    onboarding_completed: true,
    theme: "system",
    device_auth: true,
    limit_container_steps: null,
    limit_pipeline_runs: 1,
    limit_ssh_per_server: 2,
    limit_git_network: 4,
    limit_discovery: 2,
  };
  /** Each project's own settings, by project ID; settings.get with meta.project_id reads them. */
  const projects: Record<string, { mode: string | null }> = {};
  let deviceAuth = { supported: true, method: "local_authentication", reason: "" };
  const calls: { method: string; input: unknown; meta?: unknown }[] = [];
  const handlers = new Map<string, Set<Handler>>();
  const answers: Record<string, (input: never, meta?: { project_id?: string }) => unknown> = {
    "engine.status": () => ({
      state: "ready",
      active_jobs: 0,
      engine_version: "0.1.0",
      protocol: "1.0",
      log_level: "info",
      vault: { state: "ready" },
      git: { state: "ready", version: "2.47.0" },
      runtime: { state: "ready", product: "Docker Desktop", version: "4.50.0" },
    }),
    "job.list": () => ({ jobs: [], next_before_job_id: null }),
    // Onboarding is finished unless a test says otherwise (E09-05).
    "settings.get": (_input: never, meta?: { project_id?: string }) => {
      const id = meta?.project_id;
      if (id === undefined) return { settings: { ...settings } };
      const project = projects[id];
      if (!project) throw Object.assign(new Error("no project has that ID"), { code: "PROJECT_NOT_FOUND" });
      return { settings: { ...settings }, project: { ...project } };
    },
    "settings.project.set": (input: { mode: string | null }, meta?: { project_id?: string }) => {
      const project = projects[meta?.project_id ?? ""];
      if (!project) throw Object.assign(new Error("no project has that ID"), { code: "PROJECT_NOT_FOUND" });
      project.mode = input.mode;
      return { project: { ...project } };
    },
    "settings.set": (input: { values: Record<string, unknown> }) => {
      Object.assign(settings, input.values);
      return { settings: { ...settings } };
    },
    "runtime.guide": () => READY_GUIDE,
  };
  let seq = 0;
  let onStatus: ((s: EngineStatus) => void) | undefined;

  const engine = {
    call: async (method: string, input: unknown, meta?: unknown) => {
      calls.push({ method, input, meta });
      const answer = answers[method];
      if (!answer) throw new Error(`no answer for ${method}`);
      return answer(input as never, meta as { project_id?: string } | undefined);
    },
    events: {
      subscribe: async (topic: string, handler: Handler) => {
        const set = handlers.get(topic) ?? new Set();
        set.add(handler);
        handlers.set(topic, set);
        return async () => {
          set.delete(handler);
        };
      },
    },
    openExternal: async () => true,
    restartEngine: async () => true,
    deviceAuthStatus: async () => deviceAuth,
  };

  return {
    engine,
    calls,
    answers,
    /** What settings.get answers (changed by settings.set). */
    settings,
    projects,
    setDeviceAuth(d: typeof deviceAuth) {
      deviceAuth = d;
    },
    /** What watchEngine does: reports the status now, and on each `setStatus`. */
    watchEngine: async (cb: (s: EngineStatus) => void) => {
      onStatus = cb;
      return () => {};
    },
    setStatus(s: EngineStatus) {
      onStatus?.(s);
    },
    connect() {
      onStatus?.({ state: "connected", engine_version: "0.1.0", pid: 1, protocol: "1.0", reused: false });
    },
    emit(topic: string, type: string, data: unknown, epoch = "e1") {
      const e = { topic, seq: ++seq, ts: "t", epoch, type, data } as Event;
      for (const h of handlers.get(topic) ?? []) h(e);
    },
    methods: () => calls.map((c) => c.method),
  };
}

export type FakeEngine = ReturnType<typeof createFakeEngine>;

export const settle = () => new Promise((r) => setTimeout(r, 0));

/** A job.list row. */
export function job(id: string, state: string, extra: Record<string, unknown> = {}) {
  return {
    job_id: id,
    kind: "test.build",
    state,
    parent_id: null,
    project_id: null,
    attempt: 1,
    max_attempts: 1,
    correlation_id: id,
    created_at: "2026-12-03T10:00:00.000Z",
    started_at: null,
    timeout_at: null,
    finished_at: null,
    ...extra,
  };
}
