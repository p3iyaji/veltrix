import type { Workspace } from "@veltrix/ipc-types";
import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { engine } from "../ipc";
import { useEngineStore } from "./engine";
import { useSettingsStore } from "./settings";

/**
 * Workspaces (FR-01; E11-01): every workspace, active and archived, loaded on each connection.
 * The current one is the engine setting `current_workspace`, or the first active workspace if
 * that's unset, archived or gone (owner decisions 2026-12-08).
 */
export const useWorkspacesStore = defineStore("workspaces", () => {
  const settings = useSettingsStore();
  const engineStore = useEngineStore();

  const all = ref<Workspace[]>([]);
  const error = ref<unknown>();

  const active = computed(() => all.value.filter((w) => w.archived_at === null));
  const archived = computed(() => all.value.filter((w) => w.archived_at !== null));
  const current = computed<Workspace | undefined>(() => {
    const id = settings.settings?.current_workspace;
    return active.value.find((w) => w.workspace_id === id) ?? active.value[0];
  });

  async function load(): Promise<void> {
    try {
      all.value = (await engine.call("workspace.list", { include_archived: true })).workspaces;
      error.value = undefined;
    } catch (e) {
      error.value = e;
    }
  }

  /** Puts `w` in place of the copy in the list (or adds it). */
  function keep(w: Workspace): Workspace {
    const i = all.value.findIndex((x) => x.workspace_id === w.workspace_id);
    if (i >= 0) all.value.splice(i, 1, w);
    else all.value.push(w);
    return w;
  }

  async function select(id: string): Promise<void> {
    await settings.update({ current_workspace: id });
  }

  /** Creates a workspace and makes it the current one. */
  async function create(name: string): Promise<Workspace> {
    const w = keep((await engine.call("workspace.create", { name })).workspace);
    await select(w.workspace_id);
    return w;
  }

  async function rename(id: string, name: string): Promise<Workspace> {
    return keep((await engine.call("workspace.rename", { workspace_id: id, name })).workspace);
  }

  /** Archives a workspace; if it was the current one, the first active workspace takes over. */
  async function archive(id: string): Promise<Workspace> {
    const w = keep((await engine.call("workspace.archive", { workspace_id: id })).workspace);
    if (settings.settings?.current_workspace === id && current.value) await select(current.value.workspace_id);
    return w;
  }

  async function restore(id: string): Promise<Workspace> {
    return keep((await engine.call("workspace.restore", { workspace_id: id })).workspace);
  }

  let started = false;
  /** Loads on every connection; later calls do nothing. */
  function start(): void {
    if (started) return;
    started = true;
    watch(
      () => engineStore.connections,
      (n) => {
        if (n > 0) void load();
      },
      { immediate: true },
    );
  }

  return { all, active, archived, current, error, load, select, create, rename, archive, restore, start };
});
