<script setup lang="ts">
// Change plan (UX S-21, N-4, N-5; E26-06, owner decisions 2026-12-29): the plan's purpose and
// each step's exact command, with the ones that run as root (sudo) listed apart, its risk and
// whether it's undone automatically. "Approve & apply" approves through the core's native
// dialog (N-4), then applies the plan as a job whose log is shown live; when sudo asks for a
// password, a masked field comes first (N-5: used only for this plan, never stored), sent once
// and cleared. When the plan finishes, the server is inspected again so its page offers the
// next plan. Reject asks inline. A plan the server outgrew (invalidated) or that ran out
// (expired) can be made again.
import type { ChangeplanGetResult, Event, ServerListResult } from "@veltrix/ipc-types";
import { EngineError } from "@veltrix/ipc-client";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRoute, useRouter } from "vue-router";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import ConfirmBar from "@/components/veltrix/ConfirmBar.vue";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import LogViewer from "@/components/veltrix/LogViewer.vue";
import { useTopic } from "@/composables/useTopic";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { toastError } from "@/lib/errors";
import { PLAN_STATES, STEP_OUTCOMES, STEP_RISKS, templateName } from "@/lib/plans";

type Plan = ChangeplanGetResult;
type Step = Plan["steps"][number];
type Server = ServerListResult["servers"][number];

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const { announce } = useAnnouncer("change-plan");

const serverId = computed(() => String(route.params.serverId ?? ""));
const planId = computed(() => String(route.params.planId ?? ""));
const plan = ref<Plan>();
const server = ref<Server>();
/** Whether sudo asks the login user for a password, from the latest inspection. */
const sudoNeedsPassword = ref(false);
const error = ref<unknown>();

async function load() {
  try {
    const [p, list, inspection] = await Promise.all([
      engine.call("changeplan.get", { plan_id: planId.value }),
      engine.call("server.list", {}),
      engine.call("server.inspection.get", { server_id: serverId.value }),
    ]);
    plan.value = p;
    server.value = list.servers.find((s) => s.server_id === serverId.value);
    const facts = (inspection.report?.facts ?? {}) as { users?: { sudo_passwordless?: boolean | null } };
    sudoNeedsPassword.value = facts.users?.sudo_passwordless === false;
    error.value = undefined;
  } catch (e) {
    error.value = e;
  }
}
watch(planId, () => void load(), { immediate: true });

const privileged = computed(() => plan.value?.steps.filter((s) => s.privileged) ?? []);
const needsPassword = computed(() => sudoNeedsPassword.value && privileged.value.length > 0);
const decidable = computed(() => plan.value?.state === "proposed");
const applicable = computed(() => plan.value?.state === "proposed" || plan.value?.state === "approved");
const remakeable = computed(() => plan.value?.state === "invalidated" || plan.value?.state === "expired");

// ---- Approve & apply ----
const password = ref("");
const busy = ref(false);
const job = ref<string>();
const applyError = ref<unknown>();

async function approveAndApply() {
  if (!plan.value) return;
  const pw = password.value;
  password.value = "";
  busy.value = true;
  applyError.value = undefined;
  try {
    if (plan.value.state === "proposed") {
      await engine.call("changeplan.approve", { plan_id: plan.value.plan_id });
      announce(t("plan.approved"));
    }
    const r = await engine.call("changeplan.apply", {
      plan_id: plan.value.plan_id,
      ...(pw ? { sudo_password: pw } : {}),
    });
    job.value = r.job_id;
    announce(t("plan.applying"));
    await load();
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("plan.declined"));
    else applyError.value = e;
    await load();
  } finally {
    busy.value = false;
  }
}

async function jobChanged() {
  if (!job.value) return;
  const { job: j } = await engine.call("job.get", { job_id: job.value });
  if (!j.finished_at) return;
  if (j.state !== "succeeded") {
    applyError.value = j.error ? new EngineError(j.error as never) : new Error(j.state);
  }
  await load();
  announce(plan.value?.state === "applied" ? t("plan.applied") : t("plan.failed"));
  // The server changed: inspect it again, so its page offers the next plan.
  try {
    await engine.call("server.inspect", { server_id: serverId.value });
  } catch (e) {
    console.error("re-inspection failed", e);
  }
}
useTopic(
  () => (job.value ? `job/${job.value}` : undefined),
  (e: Event) => {
    if (e.type === "state") void jobChanged();
  },
);

// ---- Reject ----
const rejecting = ref(false);
async function reject() {
  if (!plan.value) return;
  busy.value = true;
  try {
    await engine.call("changeplan.reject", { plan_id: plan.value.plan_id });
    rejecting.value = false;
    announce(t("plan.rejected"));
    await load();
  } catch (e) {
    toastError(e, t("plan.rejectFailed"));
  } finally {
    busy.value = false;
  }
}

// ---- Make again ----
async function remake() {
  if (!plan.value) return;
  busy.value = true;
  try {
    const p = await engine.call("changeplan.create", { server_id: serverId.value, template: plan.value.template });
    await router.replace({ name: "change-plan", params: { serverId: serverId.value, planId: p.plan_id } });
  } catch (e) {
    toastError(e, t("servers.detail.createFailed"));
  } finally {
    busy.value = false;
  }
}

function outcome(s: Step): string | undefined {
  return s.outcome ? STEP_OUTCOMES[s.outcome] : undefined;
}
/** The failure's message, when the engine recorded one for the step. */
function failure(s: Step): string | undefined {
  const d = s.detail as { message?: unknown } | null;
  return typeof d?.message === "string" ? d.message : undefined;
}
</script>

<template>
  <div class="mx-auto flex max-w-3xl flex-col gap-5">
    <RouterLink
      :to="{ name: 'server', params: { serverId } }"
      class="text-sm underline-offset-2 hover:underline"
      data-action="back-to-server"
    >
      {{ t("plan.back", { label: server?.label ?? "" }) }}
    </RouterLink>

    <ErrorExplanation
      v-if="error"
      :error="error"
    />

    <template v-if="plan">
      <div class="flex flex-col gap-1">
        <h1 class="text-xl font-semibold">
          {{ templateName(plan.template) }}
        </h1>
        <p class="text-sm">
          {{ plan.purpose }}
        </p>
        <p
          class="text-sm text-muted-foreground"
          :data-state="plan.state"
        >
          {{ PLAN_STATES[plan.state] }}
        </p>
      </div>

      <p
        v-if="plan.state === 'invalidated'"
        class="rounded-lg border border-warning bg-warning-bg p-3 text-sm"
        role="status"
        data-banner="invalidated"
      >
        {{ t("plan.invalidated") }}
      </p>
      <p
        v-else-if="plan.state === 'expired'"
        class="rounded-lg border p-3 text-sm"
        role="status"
        data-banner="expired"
      >
        {{ t("plan.expired") }}
      </p>
      <Button
        v-if="remakeable"
        size="sm"
        class="self-start"
        :disabled="busy"
        data-action="remake"
        @click="remake"
      >
        {{ t("plan.remake") }}
      </Button>

      <!-- Privileged steps, apart (N-4) -->
      <section
        v-if="privileged.length"
        class="flex flex-col gap-2 rounded-lg border border-warning p-3"
        aria-labelledby="privileged-title"
        data-section="privileged"
      >
        <h2
          id="privileged-title"
          class="text-sm font-semibold"
        >
          {{ privileged.length === 1 ? t("plan.privilegedOne") : t("plan.privilegedMany", { count: privileged.length }) }}
        </h2>
        <p class="text-xs text-muted-foreground">
          {{ t("plan.privilegedHelp") }}
        </p>
        <ul class="flex flex-col gap-1">
          <li
            v-for="s in privileged"
            :key="s.step_id"
          >
            <pre class="overflow-x-auto whitespace-pre-wrap break-all rounded bg-muted p-2 font-mono text-xs">{{ s.commands_preview.join("\n") }}</pre>
          </li>
        </ul>
      </section>

      <!-- Every step, in order -->
      <section
        class="flex flex-col gap-2"
        aria-labelledby="steps-title"
        data-section="steps"
      >
        <h2
          id="steps-title"
          class="text-sm font-semibold"
        >
          {{ plan.steps.length === 1 ? t("plan.stepsOne") : t("plan.stepsMany", { count: plan.steps.length }) }}
        </h2>
        <ol class="flex flex-col gap-2">
          <li
            v-for="s in plan.steps"
            :key="s.step_id"
            class="flex flex-col gap-1 rounded-lg border p-3 text-sm"
            :data-step="s.key"
            :data-outcome="s.outcome ?? ''"
          >
            <div class="flex flex-wrap items-baseline justify-between gap-2">
              <span>{{ s.seq }}. {{ s.description }}</span>
              <span class="flex gap-2 text-xs">
                <span
                  v-if="s.privileged"
                  class="rounded bg-warning-bg px-1.5 text-warning"
                >{{ t("plan.sudo") }}</span>
                <span
                  class="rounded px-1.5"
                  :class="s.risk === 'high' ? 'bg-danger-bg text-danger' : s.risk === 'medium' ? 'bg-warning-bg text-warning' : 'bg-neutral-bg text-neutral'"
                  :data-risk="s.risk"
                >{{ STEP_RISKS[s.risk] }}</span>
                <span
                  v-if="outcome(s)"
                  class="font-medium"
                  :class="s.outcome === 'failed' ? 'text-danger' : 'text-success'"
                >{{ outcome(s) }}</span>
              </span>
            </div>
            <pre class="overflow-x-auto whitespace-pre-wrap break-all rounded bg-muted p-2 font-mono text-xs">{{ s.commands_preview.join("\n") }}</pre>
            <p class="text-xs text-muted-foreground">
              {{ s.reverse ? t("plan.reversible", { action: s.reverse }) : t("plan.notReversible") }}
            </p>
            <p
              v-if="s.outcome === 'failed' && failure(s)"
              class="text-xs text-danger"
              data-failure
            >
              {{ failure(s) }}
            </p>
          </li>
        </ol>
      </section>

      <ErrorExplanation
        v-if="applyError"
        :error="applyError"
      />
      <LogViewer
        v-if="job"
        :key="job"
        :job-id="job"
        :file-name="`plan-${plan.template}`"
        :rows="12"
      />

      <!-- Decide -->
      <form
        v-if="applicable && !job"
        class="flex flex-col gap-3 rounded-lg border p-3"
        data-section="decide"
        @submit.prevent="approveAndApply"
      >
        <label
          v-if="needsPassword"
          class="flex flex-col gap-1 text-sm"
        >
          <span class="font-medium">{{ t("plan.password", { user: server?.login_user ?? "" }) }}</span>
          <Input
            v-model="password"
            type="password"
            autocomplete="off"
            name="sudo_password"
            required
          />
          <span class="text-xs text-muted-foreground">{{ t("plan.passwordHelp") }}</span>
        </label>
        <div class="flex flex-wrap gap-2">
          <Button
            type="submit"
            size="sm"
            :disabled="busy || (needsPassword && !password)"
            data-action="approve-apply"
          >
            {{ decidable ? t("plan.approveApply") : t("plan.apply") }}
          </Button>
          <Button
            v-if="decidable && !rejecting"
            type="button"
            variant="outline"
            size="sm"
            :disabled="busy"
            data-action="reject"
            @click="rejecting = true"
          >
            {{ t("plan.reject") }}
          </Button>
        </div>
        <p class="text-xs text-muted-foreground">
          {{ t("plan.applyHelp") }}
        </p>
      </form>
      <ConfirmBar
        v-if="rejecting"
        :message="t('plan.rejectConfirm')"
        :confirm-label="t('plan.reject')"
        tone="danger"
        :busy="busy"
        @confirm="reject"
        @cancel="rejecting = false"
      />

      <RouterLink
        v-if="plan.state === 'applied' || plan.state === 'failed'"
        :to="{ name: 'server', params: { serverId } }"
        class="text-sm font-medium underline-offset-2 hover:underline"
        data-action="to-server"
      >
        {{ plan.state === "applied" ? t("plan.nextOnServer") : t("plan.backToServer") }}
      </RouterLink>
    </template>
  </div>
</template>
