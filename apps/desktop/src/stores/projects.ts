import type { Project, RepositoryInspectResult } from "@veltrix/ipc-types";
import { defineStore } from "pinia";
import { ref, watch } from "vue";
import { engine } from "../ipc";
import { useEngineStore } from "./engine";
import { useWorkspacesStore } from "./workspaces";

/** A repository's trust inspection, as `repository.inspect` and `project.add` answer it. */
export type TrustInspection = RepositoryInspectResult;

/**
 * The current workspace's projects (FR-01; E11-02), loaded on each connection and when the
 * workspace changes. Adding one checks its repository's trust: the screen asks the user when
 * it comes back `undecided` (owner decisions 2026-12-09).
 */
export const useProjectsStore = defineStore("projects", () => {
  const engineStore = useEngineStore();
  const workspaces = useWorkspacesStore();

  const projects = ref<Project[]>([]);
  const loaded = ref(false);
  const error = ref<unknown>();

  async function load(): Promise<void> {
    const workspace = workspaces.current?.workspace_id;
    if (!workspace) return;
    try {
      projects.value = (await engine.call("project.list", { workspace_id: workspace })).projects;
      error.value = undefined;
    } catch (e) {
      error.value = e;
    } finally {
      loaded.value = true;
    }
  }

  /**
   * Adds the folder at `path` to the current workspace; `initGit` runs `git init` there first
   * when it isn't in a repository. Rejects with the engine's error (PROJECT_NOT_IN_REPOSITORY,
   * PROJECT_EXISTS…).
   */
  async function add(path: string, initGit = false): Promise<{ project: Project; trust: TrustInspection }> {
    const workspace = workspaces.current?.workspace_id;
    if (!workspace) throw new Error("no current workspace");
    const r = await engine.call("project.add", {
      path,
      workspace_id: workspace,
      ...(initGit ? { init_git: true } : {}),
    });
    await Promise.all([load(), workspaces.load()]);
    return r;
  }

  /** The repository's trust as it is now. */
  async function inspect(repository: string): Promise<TrustInspection> {
    return engine.call("repository.inspect", { path: repository });
  }

  /**
   * Records the user's decision on `inspection`. Trusting is confirmed in a native dialog by
   * the core (and rejects with CONFIRM_DECLINED if the user cancels it).
   */
  async function decide(inspection: TrustInspection, decision: "trust" | "decline"): Promise<void> {
    // No hash: nothing in its configuration runs, so there's nothing to decide.
    if (inspection.config_hash !== null) {
      await engine.call("repository.trust", {
        path: inspection.repository,
        config_hash: inspection.config_hash,
        decision,
      });
    }
    await load();
  }

  let started = false;
  /** Loads on every connection and workspace change; later calls do nothing. */
  function start(): void {
    if (started) return;
    started = true;
    watch(
      () => [engineStore.connections, workspaces.current?.workspace_id] as const,
      ([n, workspace]) => {
        if (n > 0 && workspace) void load();
      },
      { immediate: true },
    );
  }

  return { projects, loaded, error, load, add, inspect, decide, start };
});
