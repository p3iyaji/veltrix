<script setup lang="ts">
// Settings (UX S-24, §5; E09-06): one page per section, listed on the left. Sections whose
// features aren't built yet say so plainly (owner decision 2026-12-04).
import { RefreshCw } from "@lucide/vue";
import { computed } from "vue";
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
    toast.error("The setting couldn't be saved", { description: e instanceof Error ? e.message : String(e) });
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
    title: "Guided",
    text: "Plain language, explanations as you go, and step-by-step wizards for deployments.",
  },
  {
    value: "advanced",
    title: "Advanced",
    text: "Technical terms, full detail first, raw logs and commands shown, deployments on one page.",
  },
] as const;
</script>

<template>
  <div class="flex flex-col gap-6 p-10">
    <h1 class="text-2xl">
      Settings
    </h1>
    <div class="flex flex-col gap-8 md:flex-row">
      <nav
        aria-label="Settings sections"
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
          class="text-xl"
        >
          {{ title }}
        </h2>

        <p
          v-if="!connected && section !== 'about'"
          role="status"
          class="rounded-lg bg-info-bg px-4 py-3"
        >
          {{ engineStore.level === "outside" ? "Settings are kept by the engine, in the VELTRIX desktop app." : "Waiting for the engine…" }}
        </p>

        <template v-else-if="section === 'general'">
          <GeneralSettings />
        </template>

        <template v-else-if="section === 'mode'">
          <p class="text-fg-secondary">
            Both modes can do everything, and switching never changes your projects. A project can
            have its own mode; until it does, it follows this one.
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
            VELTRIX uses the Git installed on your computer, with your own configuration and credentials. It
            needs version 2.34 or later.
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
              {{ setup.checking ? "Checking…" : "Check again" }}
            </Button>
          </div>
        </template>

        <template v-else-if="section === 'security'">
          <SecuritySettings />
        </template>

        <template v-else-if="section === 'updates'">
          <p>
            You're using VELTRIX {{ engineStore.details?.engine_version }}.
          </p>
          <p class="text-fg-secondary">
            Automatic updates, with a choice of stable or beta versions, aren't available yet. Until then,
            install new versions yourself.
          </p>
          <p class="text-fg-secondary">
            The catalogue of runtimes and frameworks VELTRIX knows is built in. Updating it separately, and
            proposing updates to your projects' versions, isn't available yet.
          </p>
        </template>

        <template v-else-if="section === 'privacy'">
          <div class="flex items-start justify-between gap-6 rounded-lg border border-border bg-raised px-5 py-4">
            <div class="flex flex-col gap-1">
              <label
                id="telemetry-label"
                for="telemetry"
                class="font-semibold"
              >Share anonymous usage data</label>
              <p
                id="telemetry-help"
                class="text-fg-secondary"
              >
                Which screens and features are used, how long jobs take, and crash reports. Never your source
                code, secrets, host names or IP addresses. Everything works with it off.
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
            Your code, secrets and servers stay on your computer. VELTRIX has no account.
          </p>
        </template>

        <template v-else-if="section === 'notifications'">
          <p>
            While VELTRIX is open, the bell in the top bar collects finished and failed jobs, jobs that were
            interrupted and can be resumed, and what happened when VELTRIX restarted.
          </p>
          <p class="text-fg-secondary">
            Choosing which notifications you get, and system notifications while VELTRIX is in the
            background, aren't available yet.
          </p>
        </template>

        <template v-else-if="section === 'diagnostics'">
          <DiagnosticsSettings />
        </template>

        <template v-else>
          <dl class="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2">
            <dt class="text-fg-secondary">
              Version
            </dt>
            <dd>{{ engineStore.details?.engine_version ?? "—" }}</dd>
            <dt class="text-fg-secondary">
              Engine protocol
            </dt>
            <dd>{{ engineStore.details?.protocol ?? "—" }}</dd>
            <dt class="text-fg-secondary">
              Licence
            </dt>
            <dd>Apache License 2.0</dd>
          </dl>
          <p class="text-fg-secondary">
            VELTRIX builds, tests and deploys your apps from your computer to your own servers. The list of
            open-source components it includes, with their licences, isn't available here yet.
          </p>
        </template>
      </section>
    </div>
  </div>
</template>
