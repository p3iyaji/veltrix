<script setup lang="ts">
// General (E09-06): appearance, onboarding again, and the job limits (Engine Spec §6.2).
import type { SettingsChange } from "@veltrix/ipc-types";
import { computed, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { LIMITS } from "@/lib/settings";
import { useSettingsStore } from "@/stores/settings";

const settings = useSettingsStore();
const router = useRouter();

const THEMES = [
  { value: "system", title: "System", text: "Light or dark, as your computer is set." },
  { value: "light", title: "Light", text: "" },
  { value: "dark", title: "Dark", text: "" },
] as const;

const theme = computed({
  get: () => settings.settings?.theme ?? "system",
  set: (value) => void save({ theme: value }),
});

async function save(values: SettingsChange, done?: string) {
  try {
    await settings.update(values);
    if (done) toast.success(done);
  } catch (e) {
    toast.error("The setting couldn't be saved", { description: e instanceof Error ? e.message : String(e) });
  }
}

// The limits are edited together and saved with one button.
type LimitKey = (typeof LIMITS)[number]["key"];
const draft = ref<Record<LimitKey, number | null>>({} as Record<LimitKey, number | null>);
function reset() {
  const s = settings.settings;
  if (!s) return;
  draft.value = Object.fromEntries(LIMITS.map((l) => [l.key, s[l.key] ?? null])) as Record<LimitKey, number | null>;
}
watch(() => settings.settings, reset, { immediate: true });

const invalid = computed(() =>
  LIMITS.filter((l) => {
    const v = draft.value[l.key];
    if (v === null) return !("automatic" in l);
    return !Number.isInteger(v) || v < l.min || v > l.max;
  }).map((l) => l.key),
);
const changed = computed(() => LIMITS.some((l) => (settings.settings?.[l.key] ?? null) !== draft.value[l.key]));

function automatic(on: boolean | "indeterminate") {
  draft.value.limit_container_steps = on === true ? null : 2;
}
</script>

<template>
  <div class="flex flex-col gap-8">
    <section
      class="flex flex-col gap-3"
      aria-labelledby="appearance"
    >
      <h3
        id="appearance"
        class="text-lg"
      >
        Appearance
      </h3>
      <RadioGroup
        v-model="theme"
        class="flex flex-col gap-2"
        aria-labelledby="appearance"
      >
        <label
          v-for="t in THEMES"
          :key="t.value"
          :for="`theme-${t.value}`"
          class="flex cursor-pointer items-center gap-3"
        >
          <RadioGroupItem
            :id="`theme-${t.value}`"
            :value="t.value"
          />
          <span>{{ t.title }}<span
            v-if="t.text"
            class="text-fg-secondary"
          > · {{ t.text }}</span></span>
        </label>
      </RadioGroup>
    </section>

    <section
      class="flex flex-col gap-3"
      aria-labelledby="onboarding"
    >
      <h3
        id="onboarding"
        class="text-lg"
      >
        Onboarding
      </h3>
      <p class="text-fg-secondary">
        Go through the first-run checks and choices again. Nothing changes until you finish.
      </p>
      <div>
        <Button
          variant="outline"
          @click="router.push({ name: 'onboarding' })"
        >
          Run onboarding again
        </Button>
      </div>
    </section>

    <section
      class="flex flex-col gap-4"
      aria-labelledby="limits"
    >
      <div class="flex flex-col gap-1">
        <h3
          id="limits"
          class="text-lg"
        >
          How much runs at once
        </h3>
        <p class="text-fg-secondary">
          More at once finishes sooner but makes your computer and servers busier. Jobs already running
          keep going; new limits apply to jobs that start after you save. Deployments to an environment
          always run one at a time.
        </p>
      </div>
      <form
        class="flex flex-col gap-4"
        @submit.prevent="save(Object.fromEntries(LIMITS.map((l) => [l.key, draft[l.key]])), 'Limits saved')"
      >
        <div
          v-for="l in LIMITS"
          :key="l.key"
          :data-limit="l.key"
          class="flex flex-wrap items-start justify-between gap-x-6 gap-y-2"
        >
          <div class="flex min-w-0 flex-1 flex-col">
            <label
              :for="l.key"
              class="font-medium"
            >{{ l.label }}</label>
            <p
              :id="`${l.key}-help`"
              class="text-sm text-fg-secondary"
            >
              {{ l.help }} {{ l.min }}–{{ l.max }}.
            </p>
          </div>
          <div class="flex items-center gap-4">
            <label
              v-if="'automatic' in l"
              class="flex items-center gap-2 text-sm"
            >
              <Checkbox
                :model-value="draft[l.key] === null"
                @update:model-value="automatic"
              />
              Automatic
            </label>
            <Input
              :id="l.key"
              :model-value="draft[l.key] ?? ''"
              type="number"
              :min="l.min"
              :max="l.max"
              :disabled="draft[l.key] === null"
              :aria-invalid="invalid.includes(l.key) || undefined"
              :aria-describedby="`${l.key}-help`"
              class="w-20"
              @update:model-value="(v) => (draft[l.key] = v === '' ? null : Number(v))"
            />
          </div>
        </div>
        <div class="flex gap-3">
          <Button
            type="submit"
            :disabled="!changed || invalid.length > 0"
          >
            Save limits
          </Button>
          <Button
            v-if="changed"
            type="button"
            variant="ghost"
            @click="reset"
          >
            Discard changes
          </Button>
        </div>
      </form>
    </section>
  </div>
</template>
