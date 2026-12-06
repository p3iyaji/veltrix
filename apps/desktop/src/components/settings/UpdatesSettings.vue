<script setup lang="ts">
// Updates & catalogue (UX S-24; E10-04): the version, whether VELTRIX checks for updates, the
// channel, what's available, and installing it. Installing waits for running jobs to finish,
// then restarts VELTRIX (Engine Spec §3.7).
import type { SettingsChange } from "@veltrix/ipc-types";
import { Download, RefreshCw } from "@lucide/vue";
import { storeToRefs } from "pinia";
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { toastError } from "@/lib/errors";
import { fullTime, timeAgo } from "@/lib/time";
import { useSettingsStore } from "@/stores/settings";
import { useUpdatesStore } from "@/stores/updates";

const { t } = useI18n();
const settings = useSettingsStore();
const updates = useUpdatesStore();
const { result, available, checking, checkedAt, error, failed, installing, progress } = storeToRefs(updates);

async function save(values: SettingsChange) {
  try {
    await settings.update(values);
  } catch (e) {
    toastError(e, t("settings.general.saveFailed"));
  }
}

const enabled = computed({
  get: () => updates.enabled,
  set: (value: boolean) => void save({ updates_enabled: value }),
});
const channel = computed({
  get: () => updates.channel,
  set: (value: string) => void save({ update_channel: value as "stable" | "beta" }),
});
const CHANNELS = [
  { value: "stable", get title() { return t("updates.channel.stable.title"); }, get text() { return t("updates.channel.stable.text"); } },
  { value: "beta", get title() { return t("updates.channel.beta.title"); }, get text() { return t("updates.channel.beta.text"); } },
] as const;

const configured = computed(() => result.value?.configured !== false);
const stage = computed(() => {
  const p = progress.value;
  if (!p) return t("updates.install.starting");
  if (p.stage === "downloading") {
    return p.total ? t("updates.install.downloadingPercent", { percent: Math.floor((p.received / p.total) * 100) }) : t("updates.install.downloading");
  }
  return p.stage === "draining" ? t("updates.install.draining") : t("updates.install.installing");
});
</script>

<template>
  <div class="flex flex-col gap-8">
    <section
      class="flex flex-col gap-3"
      aria-labelledby="version"
    >
      <h3
        id="version"
        class="text-lg"
      >
        {{ t("updates.versionTitle") }}
      </h3>
      <p>{{ t("updates.current", { version: result?.current ?? "" }) }}</p>
      <p
        v-if="!configured"
        data-updates="unconfigured"
        class="text-fg-secondary"
      >
        {{ t("updates.unconfigured") }}
      </p>

      <template v-else>
        <div
          v-if="available"
          data-updates="available"
          class="flex flex-col gap-3 rounded-lg border border-border bg-raised px-5 py-4"
        >
          <p class="font-semibold">
            {{ t("updates.available", { version: available.version }) }}
          </p>
          <p
            v-if="available.notes"
            class="whitespace-pre-line text-fg-secondary"
          >
            {{ available.notes }}
          </p>
          <p class="text-sm text-fg-secondary">
            {{ t("updates.install.explain") }}
          </p>
          <div class="flex flex-wrap items-center gap-3">
            <Button
              :disabled="installing"
              data-updates="install"
              @click="updates.install()"
            >
              <Download
                class="size-4"
                aria-hidden="true"
              />
              {{ t("updates.install.button") }}
            </Button>
            <span
              v-if="installing"
              role="status"
              class="text-sm text-fg-secondary"
            >{{ stage }}</span>
          </div>
        </div>
        <p
          v-else-if="result"
          data-updates="current"
          class="text-fg-secondary"
        >
          {{ t("updates.upToDate") }}
        </p>
        <ErrorExplanation
          v-if="error"
          :error="error"
          :context="failed === 'install' ? t('updates.install.failed') : t('updates.checkFailed')"
        />
        <div class="flex flex-wrap items-center gap-3">
          <Button
            variant="outline"
            :disabled="checking || installing"
            data-updates="check"
            @click="updates.check()"
          >
            <RefreshCw
              class="size-4"
              aria-hidden="true"
            />
            {{ checking ? t("common.checking") : t("updates.checkNow") }}
          </Button>
          <span
            v-if="checkedAt"
            class="text-sm text-fg-secondary"
          >{{ t("updates.checked") }} <time
            :datetime="checkedAt.toISOString()"
            :title="fullTime(checkedAt)"
          >{{ timeAgo(checkedAt) }}</time></span>
        </div>
      </template>
    </section>

    <section
      v-if="configured"
      class="flex flex-col gap-4"
      aria-labelledby="updates-auto"
    >
      <div class="flex items-start justify-between gap-6">
        <div class="flex flex-col gap-1">
          <h3
            id="updates-auto"
            class="text-lg"
          >
            {{ t("updates.auto.title") }}
          </h3>
          <p
            id="updates-auto-help"
            class="text-fg-secondary"
          >
            {{ t("updates.auto.help") }}
          </p>
        </div>
        <Switch
          v-model="enabled"
          data-setting="updates_enabled"
          aria-labelledby="updates-auto"
          aria-describedby="updates-auto-help"
        />
      </div>
      <RadioGroup
        v-model="channel"
        class="flex flex-col gap-2"
        :aria-label="t('updates.channel.label')"
      >
        <label
          v-for="c in CHANNELS"
          :key="c.value"
          :for="`channel-${c.value}`"
          class="flex cursor-pointer items-start gap-3"
        >
          <RadioGroupItem
            :id="`channel-${c.value}`"
            :value="c.value"
            class="mt-1"
          />
          <span class="flex flex-col">
            <span>{{ c.title }}</span>
            <span class="text-sm text-fg-secondary">{{ c.text }}</span>
          </span>
        </label>
      </RadioGroup>
    </section>

    <section
      class="flex flex-col gap-3"
      aria-labelledby="catalogue"
    >
      <h3
        id="catalogue"
        class="text-lg"
      >
        {{ t("updates.catalogueTitle") }}
      </h3>
      <p class="text-fg-secondary">
        {{ t("settings.updates.catalogue") }}
      </p>
    </section>
  </div>
</template>
