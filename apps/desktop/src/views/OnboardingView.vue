<script setup lang="ts">
// Onboarding (UX S-01, flow F-1; E09-05): welcome, prerequisite checks, privacy (telemetry
// off by default), device authentication, and mode. The choices are saved together at the
// end (settings.set), with onboarding_completed, so closing the app part-way starts again.
import type { DeviceAuthSupport } from "@veltrix/ipc-client";
import { ArrowLeft, ArrowRight, Check } from "@lucide/vue";
import { computed, nextTick, onMounted, ref, useTemplateRef, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRouter } from "vue-router";
import PrerequisiteList from "@/components/onboarding/PrerequisiteList.vue";
import { Button } from "@/components/ui/button";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import ExplainPanel from "@/components/veltrix/ExplainPanel.vue";
import { engine } from "@/ipc";
import { focusHeading } from "@/lib/focus";
import { useEngineStore } from "@/stores/engine";
import { useSettingsStore } from "@/stores/settings";
import { useSetupStore } from "@/stores/setup";

const { t } = useI18n();
const STEPS = [
  { id: "welcome", get title() { return t("onboarding.steps.welcome"); } },
  { id: "checks", get title() { return t("onboarding.steps.checks"); } },
  { id: "privacy", get title() { return t("onboarding.steps.privacy"); } },
  { id: "device", get title() { return t("onboarding.steps.device"); } },
  { id: "mode", get title() { return t("onboarding.steps.mode"); } },
] as const;
type StepId = (typeof STEPS)[number]["id"];

const MODES = [
  { value: "guided", get title() { return t("onboarding.mode.guided.title"); }, get text() { return t("onboarding.mode.guided.text"); } },
  { value: "advanced", get title() { return t("onboarding.mode.advanced.title"); }, get text() { return t("onboarding.mode.advanced.text"); } },
] as const;

const router = useRouter();
const engineStore = useEngineStore();
const settings = useSettingsStore();
const setup = useSetupStore();

const index = ref(0);
const step = computed<StepId>(() => STEPS[index.value]!.id);
const main = useTemplateRef<HTMLElement>("main");

// The choices, saved at the end. Telemetry is opt-in (NFR-16); guided for new installs.
const telemetry = ref(settings.settings?.telemetry ?? false);
const mode = ref<"guided" | "advanced">(settings.settings?.mode ?? "guided");

const deviceAuth = ref<DeviceAuthSupport>();
const saving = ref(false);
const error = ref<string>();

const outside = computed(() => engineStore.level === "outside");
const connected = computed(() => engineStore.status.state === "connected");

async function go(to: number) {
  index.value = to;
  await nextTick();
  // A new step: focus its heading so screen readers start there.
  focusHeading(main.value);
}

watch(
  [step, connected],
  ([now, isConnected]) => {
    // Home may have read the guide already; an unchecked runtime still gets its check.
    const unchecked = !setup.guide || setup.guide.state === "unchecked";
    if (now === "checks" && isConnected && unchecked && !setup.checking) void setup.check();
  },
  { immediate: true },
);

onMounted(async () => {
  try {
    deviceAuth.value = await engine.deviceAuthStatus();
  } catch {
    deviceAuth.value = { supported: false, method: "none", reason: "" };
  }
});

function deviceMethod(m: DeviceAuthSupport["method"]): string {
  switch (m) {
    case "local_authentication":
      return t("onboarding.device.method.local_authentication");
    case "windows_hello":
      return t("onboarding.device.method.windows_hello");
    case "polkit":
      return t("onboarding.device.method.polkit");
    default:
      return "";
  }
}

function deviceMissing(m: DeviceAuthSupport["method"]): string {
  switch (m) {
    case "local_authentication":
      return t("onboarding.device.missing.local_authentication");
    case "windows_hello":
      return t("onboarding.device.missing.windows_hello");
    case "polkit":
      return t("onboarding.device.missing.polkit");
    default:
      return "";
  }
}

const nextLabel = computed(() => {
  if (step.value === "welcome") return t("onboarding.getStarted");
  if (step.value === "checks" && connected.value && !setup.ready) return t("onboarding.continueAnyway");
  return t("onboarding.continue");
});

async function finish() {
  saving.value = true;
  error.value = undefined;
  try {
    await settings.update({ telemetry: telemetry.value, mode: mode.value, onboarding_completed: true });
    await router.replace({ name: "home" });
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <div class="flex min-h-screen bg-background text-fg">
    <!-- The brand panel (brand.navy on light, UX §12.1) with where you are. -->
    <aside
      class="hidden w-80 shrink-0 flex-col gap-10 bg-next px-8 py-10 text-next-fg md:flex"
      :aria-label="t('onboarding.stepsLabel')"
    >
      <span class="font-heading text-lg font-bold tracking-widest">{{ t("app.name") }}</span>
      <ol class="flex flex-col gap-3">
        <li
          v-for="(s, i) in STEPS"
          :key="s.id"
          :aria-current="i === index ? 'step' : undefined"
          class="flex items-center gap-3"
          :class="i === index ? 'font-semibold text-next-fg' : 'text-next-fg-secondary'"
        >
          <span
            class="flex size-6 items-center justify-center rounded-full border text-xs"
            :class="i === index ? 'border-next-accent text-next-accent' : 'border-next-border'"
            aria-hidden="true"
          >
            <Check
              v-if="i < index"
              class="size-3.5"
            />
            <template v-else>{{ i + 1 }}</template>
          </span>
          {{ s.title }}<span
            v-if="i < index"
            class="sr-only"
          >{{ t("onboarding.done") }}</span>
        </li>
      </ol>
    </aside>

    <main
      id="main"
      ref="main"
      class="flex flex-1 flex-col"
    >
      <div class="mx-auto flex w-full max-w-2xl flex-1 flex-col gap-8 px-8 py-12">
        <p class="text-sm text-fg-secondary">
          {{ t("onboarding.progress", { step: index + 1, total: STEPS.length }) }}
        </p>

        <section
          v-if="step === 'welcome'"
          class="flex flex-col gap-4"
        >
          <h1
            tabindex="-1"
            class="text-display"
          >
            {{ t("onboarding.welcome.title") }}
          </h1>
          <p class="text-lg text-fg-secondary">
            {{ t("onboarding.welcome.lead") }}
          </p>
          <p>
            {{ t("onboarding.welcome.intro") }}
          </p>
        </section>

        <section
          v-else-if="step === 'checks'"
          class="flex flex-col gap-6"
        >
          <div class="flex flex-col gap-2">
            <h1
              tabindex="-1"
              class="text-2xl"
            >
              {{ t("onboarding.steps.checks") }}
            </h1>
            <p class="text-fg-secondary">
              {{ t("onboarding.checks.intro") }}
            </p>
          </div>
          <div
            v-if="outside"
            role="note"
            class="rounded-lg bg-info-bg px-4 py-3"
          >
            {{ t("onboarding.checks.outside") }}
          </div>
          <div
            v-else-if="!connected"
            role="status"
            class="text-fg-secondary"
          >
            {{ t("onboarding.checks.waiting") }}
          </div>
          <PrerequisiteList v-else />
          <p
            v-if="connected && !setup.ready && !setup.checking"
            class="text-fg-secondary"
          >
            {{ t("onboarding.checks.later") }}
          </p>
        </section>

        <section
          v-else-if="step === 'privacy'"
          class="flex flex-col gap-6"
        >
          <div class="flex flex-col gap-2">
            <h1
              tabindex="-1"
              class="text-2xl"
            >
              {{ t("onboarding.steps.privacy") }}
            </h1>
            <p class="text-fg-secondary">
              {{ t("onboarding.privacy.intro") }}
            </p>
          </div>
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
                {{ t("onboarding.privacy.help") }}
              </p>
            </div>
            <Switch
              id="telemetry"
              v-model="telemetry"
              aria-labelledby="telemetry-label"
              aria-describedby="telemetry-help"
            />
          </div>
        </section>

        <section
          v-else-if="step === 'device'"
          class="flex flex-col gap-6"
        >
          <div class="flex flex-col gap-2">
            <h1
              tabindex="-1"
              class="text-2xl"
            >
              {{ t("onboarding.steps.device") }}
            </h1>
            <p class="text-fg-secondary">
              {{ t("onboarding.device.intro") }}
            </p>
          </div>
          <div
            v-if="!deviceAuth"
            role="status"
            class="text-fg-secondary"
          >
            {{ t("onboarding.device.checking") }}
          </div>
          <div
            v-else-if="deviceAuth.supported"
            data-device-auth="on"
            class="flex flex-col gap-1 rounded-lg border border-border bg-raised px-5 py-4"
          >
            <p class="font-semibold">
              {{ t("onboarding.device.on") }}
            </p>
            <p>{{ t("onboarding.device.asks", { method: deviceMethod(deviceAuth.method) }) }}</p>
          </div>
          <div
            v-else
            data-device-auth="unavailable"
            class="flex flex-col gap-2 rounded-lg border border-border bg-raised px-5 py-4"
          >
            <p class="font-semibold">
              {{ t("onboarding.device.unavailable") }}
            </p>
            <p>
              {{ t("onboarding.device.unavailableHelp") }}
            </p>
            <p v-if="deviceMissing(deviceAuth.method)">
              {{ deviceMissing(deviceAuth.method) }}
            </p>
          </div>
          <ExplainPanel>
            {{ t("onboarding.device.later") }}
          </ExplainPanel>
        </section>

        <section
          v-else
          class="flex flex-col gap-6"
        >
          <div class="flex flex-col gap-2">
            <h1
              tabindex="-1"
              class="text-2xl"
            >
              {{ t("onboarding.steps.mode") }}
            </h1>
            <p class="text-fg-secondary">
              {{ t("onboarding.mode.intro") }}
            </p>
          </div>
          <RadioGroup
            v-model="mode"
            class="flex flex-col gap-3"
            :aria-label="t('onboarding.mode.label')"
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
          <div
            v-if="error"
            role="alert"
            class="rounded-lg bg-danger-bg px-4 py-3 text-danger"
          >
            {{ t("onboarding.mode.saveFailed", { error }) }}
          </div>
        </section>

        <div class="mt-auto flex items-center justify-between gap-4 pt-4">
          <Button
            v-if="index > 0"
            variant="ghost"
            @click="go(index - 1)"
          >
            <ArrowLeft
              class="size-4"
              aria-hidden="true"
            />
            {{ t("onboarding.back") }}
          </Button>
          <span v-else />
          <Button
            v-if="step !== 'mode'"
            data-onboarding="next"
            @click="go(index + 1)"
          >
            {{ nextLabel }}
            <ArrowRight
              class="size-4"
              aria-hidden="true"
            />
          </Button>
          <Button
            v-else
            data-onboarding="finish"
            :disabled="saving || !connected"
            @click="finish"
          >
            {{ t("onboarding.finish") }}
          </Button>
        </div>
      </div>
    </main>
  </div>
</template>
