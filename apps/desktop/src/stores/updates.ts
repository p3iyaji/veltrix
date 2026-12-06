import type { UpdateChannel, UpdateCheck, UpdateProgress } from "@veltrix/ipc-client";
import { useIntervalFn } from "@vueuse/core";
import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { t } from "../i18n";
import { engine } from "../ipc";
import { useEngineStore } from "./engine";
import { useNotificationsStore } from "./notifications";
import { useSettingsStore } from "./settings";

/** How often to look for updates while VELTRIX is open (owner decision 2026-12-06). */
export const CHECK_EVERY_MS = 24 * 60 * 60 * 1000;

/**
 * Updates (FR-26; E10-04). With `updates_enabled` (the default) it checks the chosen channel
 * when the engine connects and once a day, and posts one notification per new version. It
 * never installs by itself: the user chooses *Install and restart* in Settings › Updates, and
 * the core then lets running jobs finish first (Engine Spec §3.7).
 */
export const useUpdatesStore = defineStore("updates", () => {
  const settings = useSettingsStore();
  const engineStore = useEngineStore();
  const notifications = useNotificationsStore();

  const result = ref<UpdateCheck>();
  const checking = ref(false);
  const checkedAt = ref<Date>();
  const error = ref<unknown>();
  /** What `error` is about. */
  const failed = ref<"check" | "install">();
  const installing = ref(false);
  const progress = ref<UpdateProgress>();

  const enabled = computed(() => settings.settings?.updates_enabled ?? true);
  const channel = computed<UpdateChannel>(() => settings.settings?.update_channel ?? "stable");
  const available = computed(() => (result.value?.available ? result.value : undefined));

  async function check(): Promise<void> {
    if (checking.value || engineStore.level === "outside") return;
    checking.value = true;
    error.value = undefined;
    failed.value = undefined;
    try {
      result.value = await engine.updateCheck(channel.value);
      checkedAt.value = new Date();
      const found = result.value;
      if (found.available && found.version) {
        // One notice per version: checking again doesn't repeat it.
        if (!notifications.notices.some((n) => n.id === `update:${found.version}`)) {
          notifications.add({
            id: `update:${found.version}`,
            tone: "info",
            title: t("updates.notice.title", { version: found.version }),
            body: t("updates.notice.body"),
            to: "/settings/updates",
          });
        }
      }
    } catch (e) {
      error.value = e;
      failed.value = "check";
    } finally {
      checking.value = false;
    }
  }

  /** Installs the available update; VELTRIX restarts when it's done, so this only returns on failure. */
  async function install(): Promise<void> {
    if (!available.value || installing.value) return;
    installing.value = true;
    error.value = undefined;
    failed.value = undefined;
    progress.value = undefined;
    const stop = await engine.onUpdateProgress((p) => (progress.value = p));
    try {
      await engine.updateInstall(channel.value);
    } catch (e) {
      error.value = e;
      failed.value = "install";
    } finally {
      installing.value = false;
      await stop();
    }
  }

  let started = false;
  /** Checks on each connection and daily while updates are on; later calls do nothing. */
  function start(): void {
    if (started) return;
    started = true;
    watch(
      [() => engineStore.connections, enabled, channel, () => settings.settings !== undefined],
      ([connections, on, , loaded]) => {
        if (loaded && on && connections > 0) void check();
      },
      { immediate: true },
    );
    useIntervalFn(() => {
      if (enabled.value) void check();
    }, CHECK_EVERY_MS);
  }

  return { result, available, checking, checkedAt, error, failed, installing, progress, enabled, channel, check, install, start };
});
