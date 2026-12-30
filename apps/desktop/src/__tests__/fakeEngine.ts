// A fake engine client and core status for shell and store tests: answers calls from a table,
// records them, and lets the test send events and change the core's status.
import { EngineError } from "@veltrix/ipc-client";
import type { Event, ProjectConfigReviewResult, ProjectGetResult } from "@veltrix/ipc-types";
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
    current_workspace: null,
  };
  /** Workspaces, as the engine keeps them (E11-01): a new install has "My workspace". */
  const workspaces: {
    workspace_id: string;
    name: string;
    created_at: string;
    archived_at: string | null;
    active_projects: number;
  }[] = [
    {
      workspace_id: "0190f6a0-0000-7000-8000-00000000ws01",
      name: "My workspace",
      created_at: "2026-12-01T09:00:00.000Z",
      archived_at: null,
      active_projects: 0,
    },
  ];
  /** Fails as the engine would: an EngineError with the catalogue code. */
  const fail = (code: string): never => {
    throw new EngineError({
      code: -32000,
      message: code,
      data: { code, message: code, retryable: false, explanation_id: code.toLowerCase().replace("_", ".") },
    } as never);
  };
  const findWs = (id: string) => workspaces.find((w) => w.workspace_id === id) ?? fail("WORKSPACE_NOT_FOUND");
  const taken = (name: string, except?: string) =>
    workspaces.some((w) => w.archived_at === null && w.workspace_id !== except && w.name.toLowerCase() === name.trim().toLowerCase());
  /**
   * Folders on the "computer" (E11-02): a repository (its executable Git settings, if any), a
   * folder inside one, or a plain folder. Projects are added from them.
   */
  const folders: Record<string, { repository: string; keys?: { key: string; value: string }[] } | "plain"> = {
    "/work/shop": { repository: "/work/shop" },
    "/work/mono/apps/web": { repository: "/work/mono" },
    "/work/hooks": { repository: "/work/hooks", keys: [{ key: "core.fsmonitor", value: "./watch.sh" }] },
    "/work/notes": "plain",
  };
  /** Trust decisions by repository: "trusted" or "declined". */
  const trust: Record<string, "trusted" | "declined"> = {};
  const projectList: {
    project_id: string;
    workspace_id: string;
    name: string;
    slug: string;
    path: string;
    repository: string;
    root: string;
    stack: { language: string | null; framework: string | null; app_type: string | null };
    environments: { name: string; kind: string }[];
    status: string;
    created_at: string;
    archived_at: string | null;
    git_trust: string;
  }[] = [];
  const inspection = (repository: string) => {
    const f = Object.values(folders).find((x) => x !== "plain" && x.repository === repository);
    const keys = f && f !== "plain" ? (f.keys ?? []) : [];
    const hash = keys.length ? "a".repeat(64) : null;
    return {
      repository,
      config_hash: hash,
      trust: hash === null ? "none_needed" : (trust[repository] ?? "undecided"),
      changed: false,
      keys: keys.map((k) => ({ ...k, scope: "local", origin: `file:${repository}/.git/config` })),
    } as const;
  };
  const gitTrust = (repository: string) => {
    const i = inspection(repository);
    return i.trust === "none_needed" ? "none_needed" : i.trust === "trusted" ? "trusted" : "untrusted";
  };
  let pickTo: string | null = null;
  const activeProject = (meta?: { project_id?: string }) => {
    const p = projectList.find((x) => x.project_id === meta?.project_id) ?? fail("PROJECT_NOT_FOUND");
    if (p.status === "archived") fail("PROJECT_ARCHIVED");
    return p;
  };
  /** project.get's Git summary by project ID, where a test sets one. */
  const gitSummary: Record<string, unknown> = {};
  /** Each project's checked .veltrix/ folder, by project ID (missing when absent). */
  const config: Record<string, ProjectGetResult["config"]> = {};
  /** Each project's review against its last approval (E13-06), by project ID. */
  const reviews: Record<string, ProjectConfigReviewResult> = {};
  /** Whether the native dialog confirming a configuration approval is confirmed. */
  let approvalConfirmed = true;
  /** Each project's own settings, by project ID; settings.get with meta.project_id reads them. */
  const projects: Record<string, { mode: string | null }> = {};
  let exportTo: string | undefined;
  /** Whether the native dialog for trusting a repository is confirmed. */
  let trustConfirmed = true;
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
  /** Discovery results by project (E17-01): set by discovery.run, or by a test. */
  const profiles: Record<string, ReturnType<typeof sampleProfile>> = {};
  /** The answers saved by discovery.answers.save, by project. */
  const savedAnswers: Record<string, Record<string, unknown>> = {};
  /** Projects whose files were written (generate.apply), and what each apply was asked. */
  const confirmed = new Set<string>();
  const applied: Record<string, { run_id: string; skip_changes?: string[]; key?: string }[]> = {};
  /** What generate.apply offers for committing, by project (E17-04; "ready" when unset). */
  const commitOffer: Record<string, "ready" | "untrusted" | "unavailable"> = {};
  /** git.commit calls by project, and the error code a project's commit fails with. */
  const commits: Record<string, { message: string; paths: string[]; key?: string }[]> = {};
  const commitFails: Record<string, string> = {};
  /** project.caches.clear calls by project, and the error code a project's clear fails with (E18-03). */
  const cachesCleared: Record<string, number> = {};
  const cacheClearFails: Record<string, string> = {};
  /** Findings generate.preview reports per project (what must be fixed first). */
  const previewFindings: Record<string, string[]> = {};
  /** Projects discovery.run was called for, in order. */
  const analysed: string[] = [];
  const answers: Record<string, (input: never, meta?: { project_id?: string }) => unknown> = {
    "logs.read": () => ({ lines: [], next_seq: null, truncated: false }),
    "approval.list": () => ({ count: 0, items: [] }),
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
    "workspace.list": (input: { include_archived?: boolean }) => ({
      workspaces: workspaces.filter((w) => input.include_archived || w.archived_at === null).map((w) => ({ ...w })),
    }),
    "workspace.create": (input: { name: string }) => {
      if (taken(input.name)) fail("WORKSPACE_NAME_TAKEN");
      const w = {
        workspace_id: `0190f6a0-0000-7000-8000-0000000000${String(workspaces.length + 1).padStart(2, "0")}`,
        name: input.name.trim(),
        created_at: "2026-12-08T09:00:00.000Z",
        archived_at: null,
        active_projects: 0,
      };
      workspaces.push(w);
      return { workspace: { ...w } };
    },
    "workspace.rename": (input: { workspace_id: string; name: string }) => {
      const w = findWs(input.workspace_id);
      if (taken(input.name, w.workspace_id)) fail("WORKSPACE_NAME_TAKEN");
      w.name = input.name.trim();
      return { workspace: { ...w } };
    },
    "workspace.archive": (input: { workspace_id: string }) => {
      const w = findWs(input.workspace_id);
      if (w.active_projects > 0) fail("WORKSPACE_NOT_EMPTY");
      if (workspaces.filter((x) => x.archived_at === null).length <= 1) fail("WORKSPACE_LAST");
      w.archived_at = "2026-12-08T10:00:00.000Z";
      return { workspace: { ...w } };
    },
    "workspace.restore": (input: { workspace_id: string }) => {
      const w = findWs(input.workspace_id);
      if (taken(w.name, w.workspace_id)) fail("WORKSPACE_NAME_TAKEN");
      w.archived_at = null;
      return { workspace: { ...w } };
    },
    "project.list": (input: { workspace_id?: string; include_archived?: boolean }) => ({
      projects: projectList
        .filter((p) => !input.workspace_id || p.workspace_id === input.workspace_id)
        .filter((p) => input.include_archived || p.status === "active")
        .map((p) => ({ ...p, git_trust: gitTrust(p.repository) })),
    }),
    "project.add": (input: { path: string; workspace_id: string; init_git?: boolean }) => {
      const ws = findWs(input.workspace_id);
      let f = folders[input.path] ?? fail("PROJECT_FOLDER_NOT_FOUND");
      if (f === "plain") {
        if (!input.init_git) fail("PROJECT_NOT_IN_REPOSITORY");
        f = folders[input.path] = { repository: input.path };
      }
      const root = input.path === f.repository ? "." : input.path.slice(f.repository.length + 1);
      if (projectList.some((p) => p.repository === f.repository && p.root === root)) fail("PROJECT_EXISTS");
      const name = input.path.split("/").at(-1)!;
      const p = {
        project_id: `0190f6a0-0000-7000-8000-0000000001${String(projectList.length + 1).padStart(2, "0")}`,
        workspace_id: ws.workspace_id,
        name,
        slug: name,
        path: input.path,
        repository: f.repository,
        root,
        stack: { language: null, framework: null, app_type: null },
        environments: [],
        status: "active",
        created_at: "2026-12-09T09:00:00.000Z",
        archived_at: null,
        git_trust: gitTrust(f.repository),
      };
      projectList.push(p);
      ws.active_projects += 1;
      return { project: { ...p }, trust: inspection(f.repository) };
    },
    "project.get": (_input: never, meta?: { project_id?: string }) => {
      const p = projectList.find((x) => x.project_id === meta?.project_id) ?? fail("PROJECT_NOT_FOUND");
      const i = inspection(p.repository);
      return {
        project: { ...p, git_trust: gitTrust(p.repository) },
        git: gitSummary[p.project_id] ?? {
          state: "ready",
          branch: "main",
          commit: { sha: "a1b2c3d4e5f6", subject: "Add the checkout", author: "Sam", committed_at: "2026-12-09T08:00:00Z" },
          changes: 2,
          upstream: "origin/main",
          ahead: 1,
          behind: 0,
        },
        config: config[p.project_id] ?? { state: "missing" },
        discovery: { state: profiles[p.project_id] ? "current" : "none" },
        next_action:
          p.status === "archived"
            ? null
            : i.trust === "undecided"
            ? { id: "review_trust", available: true }
            : !profiles[p.project_id]
              ? p.stack.language === null
                ? { id: "analyse", available: true }
                : null
              : profiles[p.project_id]!.requires_confirmation.length > 0
                ? { id: "review_discovery", available: true }
                : confirmed.has(p.project_id)
                  ? null
                  : { id: "write_files", available: true },
      };
    },
    "discovery.run": (_input: never, meta?: { project_id?: string }) => {
      const p = projectList.find((x) => x.project_id === meta?.project_id) ?? fail("PROJECT_NOT_FOUND");
      profiles[p.project_id] = sampleProfile();
      analysed.push(p.project_id);
      return { job_id: "0190f6a0-0000-7000-8000-0000000disc1", state: "queued", stream: "job/0190f6a0-0000-7000-8000-0000000disc1" };
    },
    "discovery.profile.get": (_input: never, meta?: { project_id?: string }) =>
      profiles[meta?.project_id ?? ""] ?? fail("DISCOVERY_NOT_RUN"),
    "discovery.answers.save": (input: { run_id: string; answers: Record<string, unknown> }, meta?: { project_id?: string }) => {
      const id = meta?.project_id ?? "";
      const profile = profiles[id] ?? fail("DISCOVERY_NOT_RUN");
      const missing = profile.requires_confirmation.filter((k) => !(k in input.answers));
      if (missing.length) fail("DISCOVERY_ANSWERS_INCOMPLETE");
      savedAnswers[id] = input.answers;
      for (const [k, v] of Object.entries(input.answers)) {
        const f = profile.fields[k] as { value: unknown; provenance: string; requires_confirmation: boolean };
        f.value = v;
        f.provenance = "user";
        f.requires_confirmation = false;
      }
      profile.requires_confirmation = [];
      return { run_id: "0190f6a0-0000-7000-8000-0000000ans01", answered: Object.keys(input.answers).length };
    },
    "generate.preview": (_input: never, meta?: { project_id?: string }) => {
      const profile = profiles[meta?.project_id ?? ""] ?? fail("DISCOVERY_NOT_RUN");
      if (profile.requires_confirmation.length) fail("DISCOVERY_ANSWERS_INCOMPLETE");
      const preview = samplePreview(profile.run_id);
      const findings = previewFindings[meta?.project_id ?? ""];
      if (findings) {
        preview.findings = findings;
        preview.ready = false;
      }
      return preview;
    },
    "generate.apply": (input: { run_id: string; skip_changes?: string[] }, meta?: { project_id?: string; idempotency_key?: string }) => {
      const id = meta?.project_id ?? "";
      (applied[id] ??= []).push({ ...input, key: meta?.idempotency_key });
      confirmed.add(id);
      const written = samplePreview(input.run_id)
        .files.filter((f) => (f.status === "new" || f.status === "changed") && !(f.change && input.skip_changes?.includes(f.change)))
        .map((f) => f.path);
      return {
        written,
        skipped: [],
        config_hash: "abc",
        commit_offer: { state: commitOffer[id] ?? "ready", message: "Add VELTRIX configuration" },
      };
    },
    "project.caches.clear": (_input: never, meta?: { project_id?: string }) => {
      const id = meta?.project_id ?? "";
      const code = cacheClearFails[id];
      if (code) fail(code);
      (cachesCleared[id] ??= 0);
      cachesCleared[id] += 1;
      return { volumes: 2, images: 1 };
    },
    "git.commit": (input: { message: string; paths: string[] }, meta?: { project_id?: string; idempotency_key?: string }) => {
      const id = meta?.project_id ?? "";
      const code = commitFails[id];
      if (code) fail(code);
      (commits[id] ??= []).push({ ...input, key: meta?.idempotency_key });
      return { sha: "0123456789abcdef0123456789abcdef01234567" };
    },
    "project.rename": (input: { name: string }, meta?: { project_id?: string }) => {
      const p = activeProject(meta);
      p.name = input.name.trim();
      return { project: { ...p } };
    },
    "project.move": (input: { workspace_id: string }, meta?: { project_id?: string }) => {
      const p = activeProject(meta);
      const to = findWs(input.workspace_id);
      if (to.archived_at !== null) fail("WORKSPACE_NOT_FOUND");
      findWs(p.workspace_id).active_projects -= 1;
      to.active_projects += 1;
      p.workspace_id = to.workspace_id;
      return { project: { ...p } };
    },
    "project.archive": (_input: never, meta?: { project_id?: string }) => {
      const p = projectList.find((x) => x.project_id === meta?.project_id) ?? fail("PROJECT_NOT_FOUND");
      if (p.status === "active") {
        p.status = "archived";
        p.archived_at = "2026-12-09T12:00:00.000Z";
        findWs(p.workspace_id).active_projects -= 1;
      }
      return { project: { ...p } };
    },
    "project.restore": (_input: never, meta?: { project_id?: string }) => {
      const p = projectList.find((x) => x.project_id === meta?.project_id) ?? fail("PROJECT_NOT_FOUND");
      if (p.status === "archived") {
        const ws = findWs(p.workspace_id);
        if (ws.archived_at !== null) fail("PROJECT_WORKSPACE_ARCHIVED");
        p.status = "active";
        p.archived_at = null;
        ws.active_projects += 1;
      }
      return { project: { ...p } };
    },
    "project.delete": (input: { confirm_name: string }, meta?: { project_id?: string }) => {
      const i = projectList.findIndex((x) => x.project_id === meta?.project_id);
      const p = projectList[i] ?? fail("PROJECT_NOT_FOUND");
      if (p.status !== "archived") fail("PROJECT_NOT_ARCHIVED");
      if (input.confirm_name !== p.name) fail("PROJECT_NAME_MISMATCH");
      projectList.splice(i, 1);
      return { project_id: p.project_id, name: p.name, repository_forgotten: true, removed: { jobs: 2 }, caches_cleared: false };
    },
    "repository.inspect": (input: { path: string }) => inspection(input.path),
    "repository.trust": (input: { path: string; decision: "trust" | "decline" }) => {
      if (input.decision === "trust" && !trustConfirmed) fail("CONFIRM_DECLINED");
      trust[input.path] = input.decision === "trust" ? "trusted" : "declined";
      return { repository: input.path, trust: trust[input.path] };
    },
    "project.config.review": (_input: never, meta?: { project_id?: string }) =>
      reviews[meta?.project_id ?? ""] ?? fail("VALIDATION_SCHEMA"),
    "project.config.approve": (input: { config_hash: string }, meta?: { project_id?: string }) => {
      const r = reviews[meta?.project_id ?? ""] ?? fail("VALIDATION_SCHEMA");
      if (input.config_hash !== r.config_hash) fail("VALIDATION_CONFIG_DRIFT");
      if (r.changes.length && !approvalConfirmed) fail("CONFIRM_DECLINED");
      const n = r.changes.length;
      reviews[meta?.project_id ?? ""] = { ...r, approved_hash: r.config_hash, first: false, changes: [] };
      const c = config[meta?.project_id ?? ""];
      if (c && c.state !== "missing") c.review = { needed: false, first: false, changes: 0 };
      return { approved_hash: r.config_hash, changes: n };
    },
    /** The head catalogue (E12-02): none until a test sets one. */
    "catalogue.get": () => ({ head: null }),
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
    /** The core's folder picker: `pickTo` is what the user chooses (null: they cancel). */
    pickFolder: async () => {
      calls.push({ method: "pick_folder", input: {} });
      return pickTo;
    },
    /** The core's Save dialog and audit.export: `exportTo` is what the user picks. */
    exportAudit: async (fileName: string) => {
      calls.push({ method: "export_audit", input: { fileName } });
      if (exportTo === undefined) return { exported: false as const };
      return { exported: true as const, path: exportTo, records: 3, last_hash: null };
    },
    /** The core's Open dialog and server.key.import (E25-03): answered by `answers["server.key.import"]`. */
    importServerKey: async (serverId: string, passphrase?: string, replace?: boolean) => {
      const input = { server_id: serverId, passphrase, replace: replace ?? false };
      calls.push({ method: "import_server_key", input });
      const answer = answers["server.key.import"];
      if (!answer) return { imported: false as const };
      return { imported: true as const, ...(answer(input as never) as object) } as never;
    },
    /** The core's Save dialog and logs.export: `exportTo` is what the user picks. */
    /** The core's Save dialog and release.sbom.export: `exportTo` is what the user picks. */
    exportSbom: async (projectId: string, rid: string) => {
      calls.push({ method: "export_sbom", input: { projectId, rid } });
      if (exportTo === undefined) return { exported: false as const };
      return { exported: true as const, path: exportTo, bytes: 1234 };
    },
    exportLog: async (jobId: string, fileName: string) => {
      calls.push({ method: "export_log", input: { jobId, fileName } });
      if (exportTo === undefined) return { exported: false as const };
      return { exported: true as const, path: exportTo, lines: 3, truncated: false };
    },
  };

  return {
    engine,
    calls,
    answers,
    /** Discovery results by project, and the answers saved (E17-01). */
    profiles,
    savedAnswers,
    /** generate.apply calls by project (E17-03). */
    applied,
    /** The commit offer, git.commit calls and failures by project (E17-04). */
    commitOffer,
    commits,
    commitFails,
    /** project.caches.clear calls and failures by project (E18-03). */
    cachesCleared,
    cacheClearFails,
    previewFindings,
    analysed,
    /** What settings.get answers (changed by settings.set). */
    settings,
    projects,
    /** The workspaces workspace.* answers from. */
    workspaces,
    /** The projects project.* answers from, the folders they come from, and trust decisions. */
    projectList,
    folders,
    gitSummary,
    config,
    reviews,
    trust,
    /** What the folder picker gives (null: the user cancels). */
    setPickTo(path: string | null) {
      pickTo = path;
    },
    /** Whether the native dialog confirming a configuration approval is confirmed. */
    setApprovalConfirmed(ok: boolean) {
      approvalConfirmed = ok;
    },
    /** Whether the native dialog confirming trust is confirmed. */
    setTrustConfirmed(ok: boolean) {
      trustConfirmed = ok;
    },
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

const ev = (file: string, line: number) => ({ source: { file, pointer: null, line }, detector: "laravel.services@1.1.0" });

/** A discovery result for a Laravel app (E17-01): settled fields, a database to choose, workers
 *  and secrets to keep or skip, and a version to choose. */
export function sampleProfile() {
  const settled = (value: unknown) => ({
    value, provenance: "detected", confidence: "high", because: [], candidates: [], requires_confirmation: false, reasons: [],
  });
  return {
    run_id: "0190f6a0-0000-7000-8000-0000000disc1",
    head: "a1b2c3d",
    dirty: false,
    versions: { engine: "0.1.0", packs: { core: "1.1.0", laravel: "1.1.0" }, catalogue: null },
    summary: { language: "php", framework: "laravel", framework_version: "12.74.0", app_type: "server" },
    fields: {
      framework: settled("laravel"),
      "package_managers.node": settled("npm"),
      "tests.framework": settled("pest"),
      "build.frontend.tool": settled("vite"),
      "services.primary_database": {
        value: null, provenance: "detected", confidence: "medium", because: [],
        candidates: [
          { value: "mysql", provenance: "detected", confidence: "medium", because: [ev(".env.example", 23)] },
          { value: "sqlite", provenance: "detected", confidence: "low", because: [ev("config/database.php", 19)] },
        ],
        requires_confirmation: true, reasons: ["the files disagree about the database"],
      },
      "processes.workers": {
        value: [{ name: "queue", command: ["php", "artisan", "queue:work", "--tries=3"], count: 1 }],
        provenance: "inferred", confidence: "medium", because: [ev(".env.example", 12)], candidates: [],
        requires_confirmation: true, reasons: ["QUEUE_CONNECTION=redis means a worker"],
      },
      "env.secrets": {
        value: ["APP_KEY", "DB_PASSWORD"], provenance: "inferred", confidence: "medium", because: [ev(".env.example", 3)], candidates: [],
        requires_confirmation: true, reasons: ["these become production secrets, set in the vault: confirm the list"],
      },
      "runtime.php.selected": {
        value: "8.4", provenance: "default", confidence: "high", because: [],
        candidates: [{ value: "8.3", provenance: "default", confidence: "high", because: [] }],
        requires_confirmation: true, reasons: ["choose the PHP version"],
      },
    } as Record<string, unknown>,
    requires_confirmation: ["services.primary_database", "processes.workers", "env.secrets", "runtime.php.selected"],
    proposal: {},
    code_changes: [],
    warnings: [],
    skipped: [],
    index: { files: 10, total_size: 1000, categories: {}, languages: {}, manifests: [], lock_files: [], partial: null, too_large: [], links_outside: [] },
    monorepo: null,
    inputs: { fingerprint: "f" },
    baseline: null,
    changes: [],
    dismissed: 0,
  };
}

/** What generate.preview answers (E17-03): a written config file, a proposed code change,
 *  files waiting for the catalogue, one left alone, one up to date. */
export function samplePreview(run_id: string) {
  return {
    run_id,
    ready: true,
    findings: [] as string[],
    files: [
      { path: ".veltrix/project.json", kind: "config", status: "new", diff: "--- a/.veltrix/project.json\n+++ b/.veltrix/project.json\n@@ -0,0 +1,1 @@\n+{}\n", reason: null, change: null },
      { path: "bootstrap/app.php", kind: "code", status: "changed", diff: "+        $middleware->trustProxies(at: '*');\n", reason: null, change: "laravel.trust_proxies" },
      { path: ".veltrix/dependencies.json", kind: "config", status: "waiting", diff: null, reason: "needs the catalogue, which isn't installed yet", change: null },
      { path: "Dockerfile", kind: "generated", status: "theirs", diff: null, reason: "Dockerfile is your own file: VELTRIX doesn't replace it.", change: null },
      { path: ".dockerignore", kind: "generated", status: "unchanged", diff: null, reason: null, change: null },
    ] as { path: string; kind: string; status: string; diff: string | null; reason: string | null; change: string | null }[],
  };
}
