<script setup lang="ts">
// Compare environments (Scenario K, UX F-11; E27-04, owner decisions 2026-12-29): two
// environments side by side from environment.compare. Secrets the second is missing come
// first, each with "Declare in <b>" (adds the name to its file, which can then be committed);
// then every variable (values differ, or one is absent), every secret name with whether each
// declares it and has a value, and the settings that differ. Never a secret's value.
import type { EnvironmentCompareResult } from "@veltrix/ipc-types";
import { EngineError } from "@veltrix/ipc-client";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { toast } from "vue-sonner";
import { Button } from "@/components/ui/button";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { POLICIES, valueLabel } from "@/lib/environments";
import { toastError } from "@/lib/errors";

const props = defineProps<{ projectId: string; names: string[] }>();
const { t } = useI18n();
const { announce } = useAnnouncer("compare");
const meta = computed(() => ({ project_id: props.projectId }));

function defaultPair(): [string, string] {
  const n = props.names;
  if (n.includes("staging") && n.includes("production")) return ["staging", "production"];
  return [n[0] ?? "", n[1] ?? ""];
}
const [a0, b0] = defaultPair();
const a = ref(a0);
const b = ref(b0);
const result = ref<EnvironmentCompareResult>();
const error = ref<unknown>();

async function load() {
  if (!a.value || !b.value || a.value === b.value) {
    result.value = undefined;
    return;
  }
  try {
    result.value = await engine.call("environment.compare", { a: a.value, b: b.value }, meta.value);
    error.value = undefined;
  } catch (e) {
    error.value = e;
  }
}
watch([a, b], () => void load(), { immediate: true });

/** What a setting is called on screen. */
function settingLabel(key: string): string {
  const fixed: Record<string, string> = {
    kind: t("compare.settings.kind"),
    target: t("compare.settings.target"),
    "deploy.method": t("compare.settings.method"),
    "deploy.promote_from": t("compare.settings.promoteFrom"),
    domains: t("compare.settings.domains"),
    "proxy.tls": t("compare.settings.tls"),
    "processes.scheduler.enabled": t("compare.settings.scheduler"),
  };
  if (fixed[key]) return fixed[key];
  const worker = /^processes\.workers\.(.+)\.count$/.exec(key);
  if (worker) return t("compare.settings.workers", { name: worker[1] });
  const policy = POLICIES.find((p) => `policies.${p.key}` === key || `policies.${p.path.join(".")}` === key);
  if (policy) return policy.label;
  if (key === "policies.approval_expires") return t("compare.settings.approvalExpires");
  return key;
}
function shown(v: string | null): string {
  return v === null ? t("compare.absent") : valueLabel(v);
}

// ---- Declaring a missing secret in b ----
const declaring = ref<string>();
const written = ref(false);
async function declare(name: string) {
  declaring.value = name;
  try {
    const got = await engine.call("environment.get", { name: b.value }, meta.value);
    const env = (got.environment ?? {}) as Record<string, unknown>;
    const secrets = Array.isArray(env.secrets) ? [...(env.secrets as unknown[])] : [];
    secrets.push({ name });
    await engine.call("environment.save", { name: b.value, environment: { ...env, secrets }, base: got.environment }, meta.value);
    written.value = true;
    announce(t("compare.declared", { name, env: b.value }));
    await load();
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("compare.declined"));
    else toastError(e, t("compare.declareFailed"));
  } finally {
    declaring.value = undefined;
  }
}
async function commit() {
  try {
    const r = await engine.call(
      "git.commit",
      { message: t("environment.save.commitMessage", { name: b.value }), paths: [`.veltrix/environments/${b.value}.json`], generated: false },
      meta.value,
    );
    toast.success(r.sha ? t("environments.committed", { sha: r.sha.slice(0, 7) }) : t("environments.nothingToCommit"));
    written.value = false;
  } catch (e) {
    toastError(e, t("environments.commitFailed"));
  }
}

/** A declared secret that isn't required where it's declared in neither: nothing to flag. */
const differingVariables = computed(() => result.value?.variables.filter((v) => v.a !== v.b) ?? []);
</script>

<template>
  <section
    class="flex flex-col gap-3 rounded-lg border p-3 text-sm"
    aria-labelledby="compare-title"
    data-section="compare"
  >
    <h3
      id="compare-title"
      class="font-semibold"
    >
      {{ t("compare.title") }}
    </h3>
    <div class="flex flex-wrap items-end gap-2">
      <label class="flex flex-col gap-1">
        <span class="text-xs font-medium">{{ t("compare.from") }}</span>
        <select
          v-model="a"
          name="compare_a"
          class="h-9 rounded-md border bg-background px-2"
        >
          <option
            v-for="n in names"
            :key="n"
            :value="n"
          >
            {{ n }}
          </option>
        </select>
      </label>
      <label class="flex flex-col gap-1">
        <span class="text-xs font-medium">{{ t("compare.to") }}</span>
        <select
          v-model="b"
          name="compare_b"
          class="h-9 rounded-md border bg-background px-2"
        >
          <option
            v-for="n in names"
            :key="n"
            :value="n"
          >
            {{ n }}
          </option>
        </select>
      </label>
    </div>
    <p
      v-if="a === b"
      class="text-xs text-muted-foreground"
    >
      {{ t("compare.pickTwo") }}
    </p>
    <ErrorExplanation
      v-if="error"
      :error="error"
    />

    <template v-if="result">
      <!-- Missing in b -->
      <div
        v-if="result.missing.length"
        class="flex flex-col gap-2 rounded-md border border-danger bg-danger-bg p-2"
        role="status"
        data-missing
      >
        <p class="font-medium text-danger">
          {{ t("compare.missingTitle", { env: result.b }) }}
        </p>
        <ul class="flex flex-col gap-1">
          <li
            v-for="name in result.missing"
            :key="name"
            class="flex flex-wrap items-center gap-2"
            :data-missing-secret="name"
          >
            <span class="font-mono">{{ name }}</span>
            <span class="text-xs">
              {{ result.secrets.find((s) => s.name === name)?.b_declared ? t("compare.noValue") : t("compare.notDeclared") }}
            </span>
            <Button
              v-if="!result.secrets.find((s) => s.name === name)?.b_declared"
              size="sm"
              variant="outline"
              :disabled="declaring !== undefined"
              data-action="declare"
              @click="declare(name)"
            >
              {{ t("compare.declare", { env: result.b }) }}
            </Button>
          </li>
        </ul>
      </div>
      <p
        v-else
        class="text-success"
        data-complete
      >
        {{ t("compare.complete", { env: result.b }) }}
      </p>
      <div
        v-if="written"
        class="flex items-center gap-2"
        data-section="compare-commit"
      >
        <span>{{ t("compare.written", { env: result.b }) }}</span>
        <Button
          size="sm"
          variant="outline"
          data-action="commit-compare"
          @click="commit"
        >
          {{ t("environment.save.commit") }}
        </Button>
      </div>

      <!-- Variables -->
      <table
        v-if="result.variables.length"
        class="w-full text-left"
        data-compare="variables"
      >
        <caption class="text-left font-medium">
          {{ t("compare.variables", { count: differingVariables.length }) }}
        </caption>
        <thead class="text-xs text-muted-foreground">
          <tr>
            <th class="py-1 font-medium">
              {{ t("compare.name") }}
            </th>
            <th class="py-1 font-medium">
              {{ result.a }}
            </th>
            <th class="py-1 font-medium">
              {{ result.b }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="v in result.variables"
            :key="v.name"
            class="border-t"
            :class="v.a !== v.b ? 'bg-warning-bg' : ''"
            :data-variable="v.name"
            :data-differs="v.a !== v.b ? 'true' : 'false'"
          >
            <td class="py-1 font-mono">
              {{ v.name }}
            </td>
            <td class="py-1">
              {{ shown(v.a) }}
            </td>
            <td class="py-1">
              {{ shown(v.b) }}
            </td>
          </tr>
        </tbody>
      </table>

      <!-- Secrets -->
      <table
        v-if="result.secrets.length"
        class="w-full text-left"
        data-compare="secrets"
      >
        <caption class="text-left font-medium">
          {{ t("compare.secrets") }}
        </caption>
        <thead class="text-xs text-muted-foreground">
          <tr>
            <th class="py-1 font-medium">
              {{ t("compare.name") }}
            </th>
            <th class="py-1 font-medium">
              {{ result.a }}
            </th>
            <th class="py-1 font-medium">
              {{ result.b }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="x in result.secrets"
            :key="x.name"
            class="border-t"
            :data-secret="x.name"
          >
            <td class="py-1 font-mono">
              {{ x.name }}<span
                v-if="!x.required"
                class="ml-1 text-xs text-muted-foreground"
              >{{ t("compare.optional") }}</span>
            </td>
            <td class="py-1">
              {{ !x.a_declared ? t("compare.absent") : x.a_set ? t("compare.set") : t("compare.notSet") }}
            </td>
            <td class="py-1">
              {{ !x.b_declared ? t("compare.absent") : x.b_set ? t("compare.set") : t("compare.notSet") }}
            </td>
          </tr>
        </tbody>
      </table>

      <!-- Settings -->
      <table
        v-if="result.settings.length"
        class="w-full text-left"
        data-compare="settings"
      >
        <caption class="text-left font-medium">
          {{ t("compare.settings.title") }}
        </caption>
        <thead class="text-xs text-muted-foreground">
          <tr>
            <th class="py-1 font-medium">
              {{ t("compare.setting") }}
            </th>
            <th class="py-1 font-medium">
              {{ result.a }}
            </th>
            <th class="py-1 font-medium">
              {{ result.b }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="x in result.settings"
            :key="x.key"
            class="border-t"
            :data-setting="x.key"
          >
            <td class="py-1">
              {{ settingLabel(x.key) }}
            </td>
            <td class="py-1">
              {{ shown(x.a) }}
            </td>
            <td class="py-1">
              {{ shown(x.b) }}
            </td>
          </tr>
        </tbody>
      </table>
      <p
        v-else
        class="text-xs text-muted-foreground"
      >
        {{ t("compare.sameSettings") }}
      </p>
    </template>
  </section>
</template>
