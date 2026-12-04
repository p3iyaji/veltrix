<script setup lang="ts">
// Onboarding (UX S-01, flow F-1; E09-05): welcome, prerequisite checks, privacy (telemetry
// off by default), device authentication, and mode. The choices are saved together at the
// end (settings.set), with onboarding_completed, so closing the app part-way starts again.
import type { DeviceAuthSupport } from "@veltrix/ipc-client";
import { ArrowLeft, ArrowRight, Check } from "@lucide/vue";
import { computed, nextTick, onMounted, ref, useTemplateRef, watch } from "vue";
import { useRouter } from "vue-router";
import PrerequisiteList from "@/components/onboarding/PrerequisiteList.vue";
import { Button } from "@/components/ui/button";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Switch } from "@/components/ui/switch";
import ExplainPanel from "@/components/veltrix/ExplainPanel.vue";
import { engine } from "@/ipc";
import { useEngineStore } from "@/stores/engine";
import { useSettingsStore } from "@/stores/settings";
import { useSetupStore } from "@/stores/setup";

const STEPS = [
  { id: "welcome", title: "Welcome" },
  { id: "checks", title: "Check your computer" },
  { id: "privacy", title: "Privacy" },
  { id: "device", title: "Device authentication" },
  { id: "mode", title: "How VELTRIX talks to you" },
] as const;
type StepId = (typeof STEPS)[number]["id"];

const router = useRouter();
const engineStore = useEngineStore();
const settings = useSettingsStore();
const setup = useSetupStore();

const index = ref(0);
const step = computed<StepId>(() => STEPS[index.value]!.id);
const heading = useTemplateRef<HTMLElement>("heading");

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
  heading.value?.focus();
}

watch(
  [step, connected],
  ([now, isConnected]) => {
    if (now === "checks" && isConnected && !setup.guide && !setup.checking) void setup.check();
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

const DEVICE_METHOD = {
  local_authentication: "Touch ID or your Mac's password",
  windows_hello: "Windows Hello (your face, fingerprint or PIN)",
  polkit: "your computer password",
  none: "",
} as const;

const DEVICE_MISSING = {
  local_authentication: "Set a password for your Mac user (System Settings › Users & Groups), then restart VELTRIX.",
  windows_hello: "Set up Windows Hello (Settings › Accounts › Sign-in options), then restart VELTRIX.",
  polkit: "Install VELTRIX from its .deb or .rpm package: the AppImage can't ask for your password.",
  none: "",
} as const;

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
      aria-label="Onboarding steps"
    >
      <span class="font-heading text-lg font-bold tracking-widest">VELTRIX</span>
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
          > (done)</span>
        </li>
      </ol>
    </aside>

    <main
      id="main"
      class="flex flex-1 flex-col"
    >
      <div class="mx-auto flex w-full max-w-2xl flex-1 flex-col gap-8 px-8 py-12">
        <p class="text-sm text-fg-secondary">
          Step {{ index + 1 }} of {{ STEPS.length }}
        </p>

        <section
          v-if="step === 'welcome'"
          class="flex flex-col gap-4"
        >
          <h1
            ref="heading"
            tabindex="-1"
            class="text-display"
          >
            Welcome to VELTRIX
          </h1>
          <p class="text-lg text-fg-secondary">
            Build, test and deploy your apps from this computer to your own servers. Nothing goes live
            without your say-so.
          </p>
          <p>
            First, a few checks and choices. It takes about a minute, and you can change every choice
            later in Settings.
          </p>
        </section>

        <section
          v-else-if="step === 'checks'"
          class="flex flex-col gap-6"
        >
          <div class="flex flex-col gap-2">
            <h1
              ref="heading"
              tabindex="-1"
              class="text-2xl"
            >
              Check your computer
            </h1>
            <p class="text-fg-secondary">
              VELTRIX needs Git to work with your code, a container runtime to build and test it, and
              your system keychain to keep secrets safe.
            </p>
          </div>
          <div
            v-if="outside"
            role="note"
            class="rounded-lg bg-info-bg px-4 py-3"
          >
            The checks run in the VELTRIX desktop app.
          </div>
          <div
            v-else-if="!connected"
            role="status"
            class="text-fg-secondary"
          >
            Waiting for the engine to start…
          </div>
          <PrerequisiteList v-else />
          <p
            v-if="connected && !setup.ready && !setup.checking"
            class="text-fg-secondary"
          >
            You can continue and fix these later: you'll be able to add projects, but not build or
            test them until every check passes.
          </p>
        </section>

        <section
          v-else-if="step === 'privacy'"
          class="flex flex-col gap-6"
        >
          <div class="flex flex-col gap-2">
            <h1
              ref="heading"
              tabindex="-1"
              class="text-2xl"
            >
              Privacy
            </h1>
            <p class="text-fg-secondary">
              Your code, secrets and servers stay on your computer. Everything in VELTRIX works with
              usage data off.
            </p>
          </div>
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
                Which screens and features are used, how long jobs take, and crash reports. Never your
                source code, secrets, host names or IP addresses. Off unless you turn it on.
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
              ref="heading"
              tabindex="-1"
              class="text-2xl"
            >
              Device authentication
            </h1>
            <p class="text-fg-secondary">
              Before VELTRIX does something risky, such as deploying to production or exporting your
              secrets, it shows what will happen in a system dialog. With device authentication it also asks
              you to prove it's you, so nobody can do it from your unlocked computer.
            </p>
          </div>
          <div
            v-if="!deviceAuth"
            role="status"
            class="text-fg-secondary"
          >
            Checking this computer…
          </div>
          <div
            v-else-if="deviceAuth.supported"
            data-device-auth="on"
            class="flex flex-col gap-1 rounded-lg border border-border bg-raised px-5 py-4"
          >
            <p class="font-semibold">
              On
            </p>
            <p>VELTRIX will ask for {{ DEVICE_METHOD[deviceAuth.method] }} before risky actions.</p>
          </div>
          <div
            v-else
            data-device-auth="unavailable"
            class="flex flex-col gap-2 rounded-lg border border-border bg-raised px-5 py-4"
          >
            <p class="font-semibold">
              Not available on this computer
            </p>
            <p>
              Risky actions will still need your confirmation in a system dialog, but VELTRIX can't ask you
              to prove it's you.
            </p>
            <p v-if="DEVICE_MISSING[deviceAuth.method]">
              {{ DEVICE_MISSING[deviceAuth.method] }}
            </p>
          </div>
          <ExplainPanel>
            You can turn device authentication off in Settings › Security. Turning it off asks you to
            authenticate first.
          </ExplainPanel>
        </section>

        <section
          v-else
          class="flex flex-col gap-6"
        >
          <div class="flex flex-col gap-2">
            <h1
              ref="heading"
              tabindex="-1"
              class="text-2xl"
            >
              How VELTRIX talks to you
            </h1>
            <p class="text-fg-secondary">
              Both modes can do everything, and switching never changes your projects. Change it any time in
              Settings.
            </p>
          </div>
          <RadioGroup
            v-model="mode"
            class="flex flex-col gap-3"
            aria-label="Mode"
          >
            <label
              v-for="m in [
                {
                  value: 'guided',
                  title: 'Guided (recommended)',
                  text: 'Plain language, explanations as you go, and step-by-step wizards for deployments. Technical detail is one click away.',
                },
                {
                  value: 'advanced',
                  title: 'Advanced',
                  text: 'Technical terms, full detail first, raw logs and commands shown by default, and deployments on a single page.',
                },
              ]"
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
            Your choices couldn't be saved: {{ error }}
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
            Back
          </Button>
          <span v-else />
          <Button
            v-if="step !== 'mode'"
            data-onboarding="next"
            @click="go(index + 1)"
          >
            {{ step === "welcome" ? "Get started" : step === "checks" && connected && !setup.ready ? "Continue anyway" : "Continue" }}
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
            Finish
          </Button>
        </div>
      </div>
    </main>
  </div>
</template>
