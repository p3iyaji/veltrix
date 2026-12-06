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
    updates_enabled: true,
    update_channel: "stable",
  };
  /** Each project's own settings, by project ID; settings.get with meta.project_id reads them. */
  const projects: Record<string, { mode: string | null }> = {};
  let exportTo: string | undefined;
  let update: { version: string; notes?: string } | undefined;
  let updateConfigured = true;
  let updateFails = false;
  let progressHandler: ((p: unknown) => void) | undefined;
  const updateStages: unknown[] = [
    { stage: "downloading", received: 50, total: 100 },
    { stage: "draining" },
  ];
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
    "audit.list": () => ({ records: [], next_after_seq: null, next_before_seq: null }),
    "audit.verify": () => ({ ok: true, checked: 0, last_good_seq: 0, from_checkpoint: null, first_broken: null }),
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
    /** The core's updater: `update` is what the channel offers (undefined: nothing newer). */
    updateCheck: async (channel: string) => {
      calls.push({ method: "update_check", input: { channel } });
      return {
        configured: updateConfigured,
        available: update !== undefined,
        current: "0.1.0",
        version: update?.version ?? null,
        notes: update?.notes ?? null,
        date: null,
      };
    },
    updateInstall: async (channel: string) => {
      calls.push({ method: "update_install", input: { channel } });
      for (const p of updateStages) progressHandler?.(p);
      if (updateFails) throw Object.assign(new Error("signature mismatch"), { code: "UPDATE_FAILED" });
    },
    onUpdateProgress: async (handler: (p: unknown) => void) => {
      progressHandler = handler;
      return () => {
        progressHandler = undefined;
      };
    },
    /** The core's Save dialog and audit.export: `exportTo` is what the user picks. */
    exportAudit: async (fileName: string) => {
      calls.push({ method: "export_audit", input: { fileName } });
      if (exportTo === undefined) return { exported: false as const };
      return { exported: true as const, path: exportTo, records: 3, last_hash: null };
    },
  };

  return {
    engine,
    calls,
    answers,
    /** What settings.get answers (changed by settings.set). */
    settings,
    projects,
    /** What the update channel offers, whether this build can update, and whether installing fails. */
    setUpdate(u: typeof update, opts: { configured?: boolean; fails?: boolean } = {}) {
      update = u;
      updateConfigured = opts.configured ?? true;
      updateFails = opts.fails ?? false;
    },
    /** Where the Save dialog "saves" (undefined: the user cancels). */
    setExportTo(path: string | undefined) {
      exportTo = path;
    },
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
