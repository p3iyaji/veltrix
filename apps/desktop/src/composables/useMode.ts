import type { ProjectSettings } from "@veltrix/ipc-types";
import { type MaybeRefOrGetter, computed, inject, toValue, watch } from "vue";
import { routeLocationKey } from "vue-router";
import { useSettingsStore } from "@/stores/settings";

export type Mode = "guided" | "advanced";

/**
 * Guided or advanced mode (FR-15, UX §7; E09-07): the project's own mode if it has one, else
 * the global one. Both modes read and write the same files and call the same operations, so
 * components only change how they present things: wording (`<GuidedTerm>`), what is open first
 * (`ExplainPanel`), and density.
 *
 * The project is `projectId` if it names one, else the route's `projectId` parameter (the project
 * screens, E11-03). Its settings are loaded the first time they're needed.
 */
export function useMode(projectId?: MaybeRefOrGetter<string | undefined>) {
  const settings = useSettingsStore();
  // No route outside the router (component stories): then only `projectId` names a project.
  const route = inject(routeLocationKey, null);
  const project = computed(() => {
    const id = toValue(projectId) ?? route?.params.projectId;
    return typeof id === "string" && id !== "" ? id : undefined;
  });

  watch(
    [project, () => settings.settings !== undefined],
    ([id, connected]) => {
      if (id && connected && !(id in settings.projects)) {
        settings.loadProject(id).catch(() => {
          // The global mode applies until the project's settings can be read.
        });
      }
    },
    { immediate: true },
  );

  const own = computed<ProjectSettings["mode"]>(() =>
    project.value ? (settings.projects[project.value]?.mode ?? null) : null,
  );
  const mode = computed<Mode>(() => own.value ?? settings.mode);

  return {
    mode,
    /** Where the mode comes from: the project's own setting, or Settings › Mode. */
    source: computed<"project" | "global">(() => (own.value ? "project" : "global")),
    guided: computed(() => mode.value === "guided"),
    advanced: computed(() => mode.value === "advanced"),
    /** Sets the project's mode when there is a project, else the global one. */
    async set(next: Mode): Promise<void> {
      if (project.value) await settings.updateProject(project.value, next);
      else await settings.update({ mode: next });
    },
    /** The project follows the global mode again. */
    async follow(): Promise<void> {
      if (project.value) await settings.updateProject(project.value, null);
    },
  };
}
