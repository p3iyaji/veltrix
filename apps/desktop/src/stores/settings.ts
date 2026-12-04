import type { Settings, SettingsChange } from "@veltrix/ipc-types";
import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { engine } from "../ipc";
import { applyTheme } from "../lib/theme";
import { useEngineStore } from "./engine";

/**
 * The app settings the engine keeps (`settings.get` / `settings.set`, E09-05): telemetry,
 * guided or advanced mode, and whether onboarding is finished. Loaded each time the engine
 * connects; undefined until then (and outside the desktop app).
 */
export const useSettingsStore = defineStore("settings", () => {
  const settings = ref<Settings>();
  const error = ref<string>();
  const engineStore = useEngineStore();
  let started = false;

  async function load(): Promise<void> {
    try {
      settings.value = (await engine.call("settings.get", {})).settings;
      error.value = undefined;
    } catch (e) {
      error.value = e instanceof Error ? e.message : String(e);
    }
  }

  /** Changes the named settings; the others keep their value. */
  async function update(values: SettingsChange): Promise<void> {
    settings.value = (await engine.call("settings.set", { values })).settings;
  }

  /** Loads on every connection. Later calls do nothing. */
  function start(): void {
    if (started) return;
    started = true;
    watch(
      () => engineStore.connections,
      () => void load(),
      { immediate: engineStore.connections > 0 },
    );
    // The page follows the Theme setting (E09-06).
    watch(
      () => settings.value?.theme,
      (theme) => {
        if (theme) applyTheme(theme);
      },
      { immediate: true },
    );
  }

  /** Guided unless the user chose advanced (UX §2: guided for new installs). */
  const mode = computed(() => settings.value?.mode ?? "guided");
  /** True once loaded and onboarding isn't finished: the app opens onboarding. */
  const needsOnboarding = computed(() => settings.value !== undefined && !settings.value.onboarding_completed);

  return { settings, error, mode, needsOnboarding, load, update, start };
});
