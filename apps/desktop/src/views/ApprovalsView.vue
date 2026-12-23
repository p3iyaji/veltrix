<script setup lang="ts">
// Approvals (UX S-22; E24-02, owner decisions 2026-12-23): everything waiting for a decision,
// across projects, oldest first. An approval gate in a run opens in place for review, with its
// instructions and what it's bound to; Approve goes through the core's native dialog (the
// engine asks for it) and Reject through an inline confirm bar. A configuration review that
// holds runs links to its review screen, where approving is native too. The list follows the
// approvals store, which counts again whenever an approval or a job changes.
import { EngineError } from "@veltrix/ipc-client";
import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import { Button } from "@/components/ui/button";
import ConfirmBar from "@/components/veltrix/ConfirmBar.vue";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { engine } from "@/ipc";
import { useAnnouncer } from "@/lib/announcer";
import { toastError } from "@/lib/errors";
import { fullTime, timeAgo } from "@/lib/time";
import { type ApprovalItem, useApprovalsStore } from "@/stores/approvals";

const { t } = useI18n();
const store = useApprovalsStore();
const { announce } = useAnnouncer("approvals");
onMounted(() => void store.refresh());

/** The item open for review, and the one asking to confirm a rejection. */
const open = ref<string>();
const rejecting = ref<string>();
const busy = ref(false);

const key = (i: ApprovalItem) => i.approval_id ?? `${i.project_id}:${i.config_hash}`;
const short = (sha: string) => sha.slice(0, 7);

function toggle(i: ApprovalItem) {
  open.value = open.value === key(i) ? undefined : key(i);
  rejecting.value = undefined;
}

async function decide(i: ApprovalItem, approve: boolean) {
  busy.value = true;
  try {
    await engine.call(
      approve ? "pipeline.gate.approve" : "pipeline.gate.reject",
      { run_id: i.run_id ?? "", stage_id: i.stage_id ?? "" },
      { project_id: i.project_id },
    );
    announce(
      approve
        ? t("approvals.approved", { stage: i.stage_name ?? "", project: i.project_name })
        : t("approvals.rejected", { stage: i.stage_name ?? "", project: i.project_name }),
    );
    open.value = undefined;
    rejecting.value = undefined;
    await store.refresh();
  } catch (e) {
    if (e instanceof EngineError && e.code === "CONFIRM_DECLINED") announce(t("approvals.declined"));
    else toastError(e, t("approvals.failed"));
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="mx-auto flex max-w-3xl flex-col gap-4">
    <div>
      <h1 class="text-xl font-semibold">
        {{ t("nav.approvals.title") }}
      </h1>
      <p class="text-sm text-muted-foreground">
        {{ t("approvals.intro") }}
      </p>
    </div>
    <ErrorExplanation
      v-if="store.failed && !store.items.length"
      :error="store.failed"
    />
    <p
      v-else-if="store.loaded && !store.items.length"
      class="rounded-lg border border-dashed p-6 text-center text-sm text-muted-foreground"
      data-empty
    >
      {{ t("approvals.empty") }}
    </p>
    <ul
      v-else
      class="flex flex-col gap-3"
      :aria-label="t('approvals.listLabel', { count: store.count })"
    >
      <li
        v-for="i in store.items"
        :key="key(i)"
        class="flex flex-col gap-2 rounded-lg border p-3"
        :data-item="i.kind"
      >
        <div class="flex flex-wrap items-start justify-between gap-2">
          <div class="flex flex-col gap-0.5">
            <span class="text-sm font-medium">
              {{
                i.kind === "pipeline_gate"
                  ? t("approvals.gate.title", { stage: i.stage_name ?? "", number: i.run_number ?? 0 })
                  : t("approvals.review.title")
              }}
            </span>
            <span class="text-xs text-muted-foreground">
              {{ i.project_name }} ·
              <span class="font-mono">{{ short(i.commit) }}</span>
              <template v-if="i.ref"> · <span class="font-mono">{{ i.ref }}</span></template>
              ·
              <time
                :datetime="i.requested_at"
                :title="fullTime(new Date(i.requested_at))"
              >{{ t("approvals.waiting", { ago: timeAgo(new Date(i.requested_at)) }) }}</time>
              <template v-if="i.expires_at">
                ·
                <time
                  :datetime="i.expires_at"
                  :title="fullTime(new Date(i.expires_at))"
                  data-expires
                >{{ t("approvals.expires", { when: timeAgo(new Date(i.expires_at)) }) }}</time>
              </template>
            </span>
          </div>
          <Button
            v-if="i.kind === 'pipeline_gate'"
            variant="outline"
            size="sm"
            :aria-expanded="open === key(i)"
            data-action="review"
            @click="toggle(i)"
          >
            {{ open === key(i) ? t("approvals.hide") : t("approvals.review.button") }}
          </Button>
          <RouterLink
            v-else
            :to="{ name: 'config-review', params: { projectId: i.project_id } }"
            class="text-sm font-medium underline"
            data-action="review-config"
          >
            {{ t("approvals.review.button") }}
          </RouterLink>
        </div>

        <p
          v-if="i.kind === 'config_review'"
          class="text-xs text-muted-foreground"
          data-held
        >
          {{ t("approvals.review.holds", { count: i.runs.length, runs: i.runs.map((r) => `#${r.number}`).join(", ") }) }}
        </p>

        <div
          v-if="i.kind === 'pipeline_gate' && open === key(i)"
          class="flex flex-col gap-3 border-t pt-3"
          data-section="review"
        >
          <p
            v-if="i.instructions"
            class="whitespace-pre-wrap text-sm"
            data-instructions
          >
            {{ i.instructions }}
          </p>
          <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs">
            <dt class="text-muted-foreground">
              {{ t("approvals.bound.project") }}
            </dt>
            <dd>{{ i.project_name }}</dd>
            <dt class="text-muted-foreground">
              {{ t("approvals.bound.run") }}
            </dt>
            <dd>
              <RouterLink
                :to="{ name: 'project-run', params: { projectId: i.project_id, number: i.run_number ?? 0 } }"
                class="underline"
                data-action="open-run"
              >
                #{{ i.run_number }}
              </RouterLink>
            </dd>
            <dt class="text-muted-foreground">
              {{ t("approvals.bound.stage") }}
            </dt>
            <dd>{{ i.stage_name }}</dd>
            <dt class="text-muted-foreground">
              {{ t("approvals.bound.commit") }}
            </dt>
            <dd class="font-mono">
              {{ i.commit }}
            </dd>
          </dl>
          <p
            v-if="i.self_approval === 'forbidden'"
            class="text-xs text-muted-foreground"
            data-forbidden
          >
            {{ t("approvals.forbidden") }}
          </p>
          <ConfirmBar
            v-if="rejecting === key(i)"
            :message="t('approvals.rejectConfirm', { stage: i.stage_name ?? '' })"
            :confirm-label="t('approvals.reject')"
            tone="danger"
            :busy="busy"
            autofocus
            @confirm="decide(i, false)"
            @cancel="rejecting = undefined"
          />
          <div
            v-else
            class="flex gap-2"
          >
            <Button
              size="sm"
              :disabled="busy || i.self_approval === 'forbidden'"
              data-action="approve"
              @click="decide(i, true)"
            >
              {{ t("approvals.approve") }}
            </Button>
            <Button
              variant="outline"
              size="sm"
              :disabled="busy"
              data-action="reject"
              @click="rejecting = key(i)"
            >
              {{ t("approvals.reject") }}
            </Button>
          </div>
        </div>
      </li>
    </ul>
  </div>
</template>
