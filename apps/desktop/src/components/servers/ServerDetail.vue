<script setup lang="ts">
// Server detail (UX S-20; E26-06, owner decisions 2026-12-29), below the add-server steps once
// they're done: the inspection report with its verdicts (Inspect runs a server.inspect job);
// "Prepare this server", which offers the next core plan the inspection says is needed
// (bootstrap, then Docker, then the edge proxy), one at a time; the Create plan menu with the
// three core plans (each says why when it doesn't apply); the server's plans; and its host key
// history. Apps and locks come with deployments (E29).
import type {
  ChangeplanListResult,
  ChangeplanTemplatesResult,
  Event,
  ServerHostkeyListResult,
  ServerInspectionGetResult,
} from "@veltrix/ipc-types";
import { EngineError } from "@veltrix/ipc-client";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRouter } from "vue-router";
import { Button } from "@/components/ui/button";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import LogViewer from "@/components/veltrix/LogViewer.vue";
import StatusBadge from "@/components/veltrix/StatusBadge.vue";
import { useTopic } from "@/composables/useTopic";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { toastError } from "@/lib/errors";
import { PLAN_STATES, templateName } from "@/lib/plans";
import { fullTime } from "@/lib/time";

const props = defineProps<{ serverId: string; label: string }>();

const { t } = useI18n();
const router = useRouter();
const { announce } = useAnnouncer("server-detail");

type Report = NonNullable<ServerInspectionGetResult["report"]>;
type Plan = ChangeplanListResult["plans"][number];
type Template = ChangeplanTemplatesResult["templates"][number];

const report = ref<Report | null>();
const templates = ref<ChangeplanTemplatesResult>();
const plans = ref<Plan[]>([]);
const hostKeys = ref<ServerHostkeyListResult["keys"]>([]);
const error = ref<unknown>();

async function load() {
  try {
    const id = { server_id: props.serverId };
    const [r, tpl, p, k] = await Promise.all([
      engine.call("server.inspection.get", id),
      engine.call("changeplan.templates", id),
      engine.call("changeplan.list", id),
      engine.call("server.hostkey.list", id),
    ]);
    report.value = r.report;
    templates.value = tpl;
    plans.value = p.plans;
    hostKeys.value = k.keys;
    error.value = undefined;
  } catch (e) {
    error.value = e;
  }
}
watch(() => props.serverId, () => void load(), { immediate: true });

// ---- Inspect ----
const inspecting = ref<string>();
const inspectError = ref<unknown>();
async function inspect() {
  inspectError.value = undefined;
  try {
    const r = await engine.call("server.inspect", { server_id: props.serverId });
    inspecting.value = r.job_id;
    announce(t("servers.detail.inspecting"));
  } catch (e) {
    inspectError.value = e;
  }
}
async function inspectChanged() {
  if (!inspecting.value) return;
  const { job } = await engine.call("job.get", { job_id: inspecting.value });
  if (!job.finished_at) return;
  inspecting.value = undefined;
  if (job.state === "succeeded") announce(t("servers.detail.inspected"));
  else inspectError.value = job.error ? new EngineError(job.error as never) : new Error(job.state);
  await load();
}
useTopic(
  () => (inspecting.value ? `job/${inspecting.value}` : undefined),
  (e: Event) => {
    if (e.type === "state") void inspectChanged();
  },
);

/** Problems first, then the rest, in the engine's order. */
const verdicts = computed(() => {
  const all = report.value?.verdicts ?? [];
  const rank = { failed: 0, warning: 1, unknown: 2, passed: 3 } as const;
  return [...all].sort((a, b) => rank[a.verdict] - rank[b.verdict]);
});

// ---- Plans ----
const creating = ref<string>();
async function createPlan(template: string) {
  creating.value = template;
  try {
    const p = await engine.call("changeplan.create", { server_id: props.serverId, template });
    await router.push({ name: "change-plan", params: { serverId: props.serverId, planId: p.plan_id } });
  } catch (e) {
    toastError(e, t("servers.detail.createFailed"));
    await load();
  } finally {
    creating.value = undefined;
  }
}

const next = computed<Template | undefined>(() =>
  templates.value?.templates.find((x) => x.name === templates.value?.next),
);
/** A plan for the next template that's waiting for a decision, to open instead of a new one. */
const pending = computed(() =>
  plans.value.find((p) => p.template === next.value?.name && (p.state === "proposed" || p.state === "approved")),
);

</script>

<template>
  <div
    class="flex flex-col gap-5"
    data-section="server-detail"
  >
    <ErrorExplanation
      v-if="error"
      :error="error"
    />

    <!-- Inspection -->
    <section
      class="flex flex-col gap-2"
      aria-labelledby="inspection-title"
      data-section="inspection"
    >
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h2
          id="inspection-title"
          class="text-base font-semibold"
        >
          {{ t("servers.detail.inspection") }}
        </h2>
        <Button
          size="sm"
          :variant="report ? 'outline' : 'default'"
          :disabled="inspecting !== undefined"
          data-action="inspect"
          @click="inspect"
        >
          {{ inspecting ? t("servers.detail.inspecting") : report ? t("servers.detail.inspectAgain") : t("servers.detail.inspect") }}
        </Button>
      </div>
      <ErrorExplanation
        v-if="inspectError"
        :error="inspectError"
      />
      <LogViewer
        v-if="inspecting"
        :key="inspecting"
        :job-id="inspecting"
        file-name="server-inspection"
        :rows="8"
      />
      <p
        v-if="report === null && !inspecting"
        class="text-sm text-muted-foreground"
        data-empty="inspection"
      >
        {{ t("servers.detail.notInspected") }}
      </p>
      <template v-if="report">
        <p class="text-xs text-muted-foreground">
          {{ t("servers.detail.inspectedAt", { when: fullTime(new Date(report.created_at)) }) }}
        </p>
        <ul
          class="flex flex-col divide-y rounded-lg border"
          data-verdicts
        >
          <li
            v-for="v in verdicts"
            :key="v.id"
            class="flex items-start gap-3 p-2 text-sm"
            :data-verdict="v.id"
          >
            <StatusBadge :status="v.verdict" />
            <span>{{ v.detail }}</span>
          </li>
        </ul>
      </template>
    </section>

    <!-- Prepare this server -->
    <section
      v-if="templates?.inspected"
      class="flex flex-col gap-2 rounded-lg border p-3"
      aria-labelledby="prepare-title"
      data-section="prepare"
    >
      <h2
        id="prepare-title"
        class="text-base font-semibold"
      >
        {{ t("servers.detail.prepare") }}
      </h2>
      <p
        v-if="!next"
        class="text-sm text-success"
        data-ready
      >
        {{ t("servers.detail.ready") }}
      </p>
      <template v-else>
        <p class="text-sm">
          {{ t("servers.detail.nextIs", { plan: templateName(next.name) }) }}
          <span class="text-muted-foreground">{{ next.purpose }}</span>
        </p>
        <p
          v-if="!next.applicable"
          class="text-sm text-warning"
          data-blocked
        >
          {{ next.reason }}
        </p>
        <div class="flex flex-wrap gap-2">
          <Button
            v-if="pending"
            size="sm"
            as-child
          >
            <RouterLink
              :to="{ name: 'change-plan', params: { serverId, planId: pending.plan_id } }"
              data-action="open-next-plan"
            >
              {{ t("servers.detail.reviewPlan", { plan: templateName(next.name) }) }}
            </RouterLink>
          </Button>
          <Button
            v-else
            size="sm"
            :disabled="!next.applicable || creating !== undefined"
            data-action="prepare"
            @click="createPlan(next.name)"
          >
            {{ t("servers.detail.makePlan", { plan: templateName(next.name) }) }}
          </Button>
        </div>
        <p class="text-xs text-muted-foreground">
          {{ t("servers.detail.prepareHelp") }}
        </p>
      </template>
    </section>

    <!-- Change plans -->
    <section
      class="flex flex-col gap-2"
      aria-labelledby="plans-title"
      data-section="plans"
    >
      <h2
        id="plans-title"
        class="text-base font-semibold"
      >
        {{ t("servers.plans.title") }}
      </h2>
      <ul
        v-if="templates"
        class="flex flex-col gap-2"
        :aria-label="t('servers.plans.create')"
        data-templates
      >
        <li
          v-for="tpl in templates.templates"
          :key="tpl.name"
          class="flex flex-wrap items-center justify-between gap-2 rounded-lg border p-2 text-sm"
          :data-template="tpl.name"
        >
          <div class="flex flex-col">
            <span class="font-medium">
              {{ templateName(tpl.name) }}
              <span
                v-if="tpl.done"
                class="ml-1 text-xs text-success"
              >{{ t("servers.plans.done") }}</span>
            </span>
            <span class="text-xs text-muted-foreground">{{ tpl.purpose }}</span>
            <span
              v-if="!tpl.applicable && tpl.reason"
              class="text-xs text-warning"
              data-reason
            >{{ tpl.reason }}</span>
          </div>
          <Button
            variant="outline"
            size="sm"
            :disabled="!tpl.applicable || creating !== undefined"
            :data-action="`create-${tpl.name}`"
            @click="createPlan(tpl.name)"
          >
            {{ creating === tpl.name ? t("servers.plans.creating") : t("servers.plans.make") }}
          </Button>
        </li>
      </ul>
      <p
        v-if="!plans.length"
        class="text-sm text-muted-foreground"
        data-empty="plans"
      >
        {{ t("servers.plans.none") }}
      </p>
      <table
        v-else
        class="w-full text-sm"
        data-plans
      >
        <caption class="sr-only">
          {{ t("servers.plans.caption", { label }) }}
        </caption>
        <thead class="text-left text-xs text-muted-foreground">
          <tr>
            <th class="py-1 font-medium">
              {{ t("servers.plans.columns.plan") }}
            </th>
            <th class="py-1 font-medium">
              {{ t("servers.plans.columns.state") }}
            </th>
            <th class="py-1 font-medium">
              {{ t("servers.plans.columns.steps") }}
            </th>
          </tr>
        </thead>
        <tbody>
          <tr
            v-for="p in plans"
            :key="p.plan_id"
            class="border-t"
            :data-plan="p.plan_id"
          >
            <td class="py-1">
              <RouterLink
                :to="{ name: 'change-plan', params: { serverId, planId: p.plan_id } }"
                class="underline-offset-2 hover:underline"
              >
                {{ templateName(p.template) }}
              </RouterLink>
            </td>
            <td
              class="py-1"
              :data-state="p.state"
            >
              {{ PLAN_STATES[p.state] }}
            </td>
            <td class="py-1 tabular-nums">
              {{ p.steps.length }}
            </td>
          </tr>
        </tbody>
      </table>
    </section>

    <!-- Host key history -->
    <section
      v-if="hostKeys.length"
      class="flex flex-col gap-2"
      aria-labelledby="hostkeys-title"
      data-section="host-keys"
    >
      <h2
        id="hostkeys-title"
        class="text-base font-semibold"
      >
        {{ t("servers.detail.hostKeys") }}
      </h2>
      <ul class="flex flex-col gap-1 text-xs">
        <li
          v-for="k in hostKeys"
          :key="k.fingerprint + k.trusted_at"
          :data-current="k.current ? 'true' : 'false'"
        >
          <span class="font-mono">{{ k.fingerprint }}</span>
          <span class="text-muted-foreground">
            · {{ k.key_type }} · {{ k.current
              ? t("servers.detail.hostKeyCurrent", { when: fullTime(new Date(k.trusted_at)) })
              : t("servers.detail.hostKeyReplaced", { when: fullTime(new Date(k.superseded_at ?? k.trusted_at)) }) }}
          </span>
        </li>
      </ul>
    </section>

    <p class="text-xs text-muted-foreground">
      {{ t("servers.detail.later") }}
    </p>
  </div>
</template>
