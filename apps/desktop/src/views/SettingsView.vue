<script setup lang="ts">
// Settings (UX S-24, §5; E09-06): one page per section, listed on the left. Sections whose
// features aren't built yet say so plainly (owner decision 2026-12-04).
import { RefreshCw } from "@lucide/vue";
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRoute } from "vue-router";
import { toast } from "vue-sonner";
import DiagnosticsSettings from "@/components/settings/DiagnosticsSettings.vue";
import GeneralSettings from "@/components/settings/GeneralSettings.vue";
import RuntimeSettings from "@/components/settings/RuntimeSettings.vue";
import SecuritySettings from "@/components/settings/SecuritySettings.vue";
import { Button } from "@/components/ui/button";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import { gitRow } from "@/lib/prerequisites";
import { SETTINGS_SECTIONS, sectionOf } from "@/lib/settings";
import { useEngineStore } from "@/stores/engine";
import { useSettingsStore } from "@/stores/settings";
import { useSetupStore } from "@/stores/setup";

const route = useRoute();
const { t } = useI18n();
const section = computed(() => sectionOf(route.params.section));
const title = computed(() => SETTINGS_SECTIONS.find((s) => s.id === section.value)!.title);

const settings = useSettingsStore();
const engineStore = useEngineStore();
const setup = useSetupStore();
const connected = computed(() => engineStore.status.state === "connected" && settings.settings !== undefined);

async function save(values: Parameters<typeof settings.update>[0]) {
  try {
    await settings.update(values);
  } catch (e) {
    toast.error(t("settings.general.saveFailed"), { description: e instanceof Error ? e.message : String(e) });
  }
}

const mode = computed({
  get: () => settings.mode,
  set: (value) => void save({ mode: value }),
});
const telemetry = computed({
  get: () => settings.settings?.telemetry ?? false,
  set: (value: boolean) => void save({ telemetry: value }),
});
const git = computed(() => gitRow(engineStore.details?.git));

const MODES = [
  {
    value: "guided",
    get title() {
      return t("settings.mode.guided.title");
    },
    get text() {
      return t("settings.mode.guided.text");
    },
  },
  {
    value: "advanced",
    get title() {
      return t("settings.mode.advanced.title");
    },
    get text() {
      return t("settings.mode.advanced.text");
    },
  },
] as const;
</script>

<template>
  <div class="flex flex-col gap-6 p-10">
    <h1 class="text-2xl">
      {{ t("settings.page.title") }}
    </h1>
    <div class="flex flex-col gap-8 md:flex-row">
      <nav
        :aria-label="t('settings.page.sectionsLabel')"
        class="md:w-56 md:shrink-0"
      >
        <ul class="flex flex-row flex-wrap gap-1 md:flex-col">
          <li
            v-for="s in SETTINGS_SECTIONS"
            :key="s.id"
          >
            <RouterLink
              :to="{ name: 'settings', params: { section: s.id } }"
              :data-section="s.id"
              :aria-current="s.id === section ? 'page' : undefined"
              class="block rounded-md px-3 py-1.5 compact:py-1"
              :class="s.id === section ? 'bg-selected font-semibold text-fg' : 'text-fg-secondary hover:bg-sunken hover:text-fg'"
            >
              {{ s.title }}
            </RouterLink>
          </li>
        </ul>
      </nav>

      <section
        class="flex max-w-2xl min-w-0 flex-1 flex-col gap-6"
        aria-labelledby="section-title"
      >
        <h2
          id="section-title"
          data-focus-target
          tabindex="-1"
          class="text-xl"
        >
          {{ title }}
        </h2>

        <p
          v-if="!connected && section !== 'about'"
          role="status"
          class="rounded-lg bg-info-bg px-4 py-3"
        >
          {{ engineStore.level === "outside" ? t("settings.page.outside") : t("settings.page.waiting") }}
        </p>

        <template v-else-if="section === 'general'">
          <GeneralSettings />
        </template>

        <template v-else-if="section === 'mode'">
          <p class="text-fg-secondary">
            {{ t("settings.mode.intro") }}
          </p>
          <RadioGroup
            v-model="mode"
            class="flex flex-col gap-3"
            aria-labelledby="section-title"
          >
            <label
              v-for="m in MODES"
              :key="m.value"
              :for="`mode-${m.value}`"
              class="flex cursor-pointer items-start gap-3 rounded-lg border px-5 py-4"
              :class="mode === m.value ? 'border-primary bg-selected' : 'border-border bg-raised'"
            >
              <RadioGroupItem
                :id="`mode-${m.value}`"
                :value="m.value"
                :aria-describedby="`mode-${m.value}-text`"
                class="mt-1"
              />
              <span class="flex flex-col gap-1">
                <span class="font-semibold">{{ m.title }}</span>
                <span
                  :id="`mode-${m.value}-text`"
                  class="text-fg-secondary"
                >{{ m.text }}</span>
              </span>
            </label>
          </RadioGroup>
        </template>

        <template v-else-if="section === 'runtime'">
          <RuntimeSettings />
        </template>

        <template v-else-if="section === 'git'">
          <div
            data-check="git"
            class="flex flex-col gap-3 rounded-lg border border-border bg-raised px-5 py-4"
          >
            <div class="flex items-center justify-between gap-3">
              <p class="font-semibold">
                {{ git.summary }}
              </p>
              <StatusBadge
                v-if="git.status !== 'running'"
                :status="git.status"
              />
            </div>
            <p v-if="git.why">
              {{ git.why }}
            </p>
            <ol
              v-if="git.steps"
              class="flex list-decimal flex-col gap-1 pl-5"
            >
              <li
                v-for="step in git.steps"
                :key="step"
              >
                {{ step }}
              </li>
            </ol>
          </div>
          <p class="text-fg-secondary">
            {{ t("settings.git.about") }}
          </p>
          <div>
            <Button
              variant="outline"
              :disabled="setup.checking"
              @click="setup.check(true)"
            >
              <RefreshCw
                class="size-4"
                aria-hidden="true"
              />
              {{ setup.checking ? t("common.checking") : t("common.checkAgain") }}
            </Button>
          </div>
        </template>

        <template v-else-if="section === 'security'">
          <SecuritySettings />
        </template>

        <template v-else-if="section === 'updates'">
          <p>
            {{ t("settings.updates.version", { version: engineStore.details?.engine_version ?? "" }) }}
          </p>
          <p class="text-fg-secondary">
            {{ t("settings.updates.automatic") }}
          </p>
          <p class="text-fg-secondary">
            {{ t("settings.updates.catalogue") }}
          </p>
        </template>

        <template v-else-if="section === 'privacy'">
          <div class="flex items-start justify-between gap-6 rounded-lg border border-border bg-raised px-5 py-4">
            <div class="flex flex-col gap-1">
              <label
                id="telemetry-label"
                for="telemetry"
                class="font-semibold"
              >{{ t("settings.privacy.telemetry") }}</label>
              <p
                id="telemetry-help"
                class="text-fg-secondary"
              >
                {{ t("settings.privacy.telemetryHelp") }}
              </p>
            </div>
            <Switch
              id="telemetry"
              v-model="telemetry"
              aria-labelledby="telemetry-label"
              aria-describedby="telemetry-help"
            />
          </div>
          <p class="text-fg-secondary">
            {{ t("settings.privacy.local") }}
          </p>
        </template>

        <template v-else-if="section === 'notifications'">
          <p>
            {{ t("settings.notifications.bell") }}
          </p>
          <p class="text-fg-secondary">
            {{ t("settings.notifications.later") }}
          </p>
        </template>

        <template v-else-if="section === 'diagnostics'">
          <DiagnosticsSettings />
        </template>

        <template v-else>
          <dl class="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2">
            <dt class="text-fg-secondary">
              {{ t("settings.about.version") }}
            </dt>
            <dd>{{ engineStore.details?.engine_version ?? t("settings.about.none") }}</dd>
            <dt class="text-fg-secondary">
              {{ t("settings.about.protocol") }}
            </dt>
            <dd>{{ engineStore.details?.protocol ?? t("settings.about.none") }}</dd>
            <dt class="text-fg-secondary">
              {{ t("settings.about.licence") }}
            </dt>
            <dd>{{ t("settings.about.licenceName") }}</dd>
          </dl>
          <p class="text-fg-secondary">
            {{ t("settings.about.what") }}
          </p>
        </template>
      </section>
    </div>
  </div>
</template>
