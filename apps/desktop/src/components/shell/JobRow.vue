<script setup lang="ts">
// One unfinished job in the jobs drawer, with its live progress from job/<id>.
import type { Event } from "@veltrix/ipc-types";
import { LoaderCircle } from "@lucide/vue";
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import { Button } from "@/components/ui/button";
import ConfirmBar from "@/components/veltrix/ConfirmBar.vue";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import { useTopic } from "@/composables/useTopic";
import { STATE_LABELS, kindLabel } from "@/lib/jobs";
import { useJobsStore, type ActiveJob } from "@/stores/jobs";

const props = defineProps<{ job: ActiveJob }>();
const emit = defineEmits<{ open: [] }>();

const progress = ref<{ step?: string; percent?: number; message?: string }>({});
useTopic(
  () => `job/${props.job.job_id}`,
  (e: Event) => {
    if (e.type === "progress") progress.value = e.data as typeof progress.value;
  },
);

const jobs = useJobsStore();
const { t } = useI18n();
const confirming = ref(false);
const busy = ref(false);
const error = ref<unknown>();

async function cancel() {
  busy.value = true;
  error.value = undefined;
  try {
    await jobs.cancel(props.job.job_id);
    confirming.value = false;
  } catch (e) {
    error.value = e;
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <li class="flex flex-col gap-2 border-b py-3 last:border-b-0 compact:gap-1 compact:py-2">
    <div class="flex items-start gap-3">
      <LoaderCircle
        :class="{ 'animate-spin': job.state === 'running' || job.state === 'preparing' }"
        class="mt-0.5 size-4 shrink-0 text-progress"
        aria-hidden="true"
      />
      <div class="flex min-w-0 flex-1 flex-col gap-0.5">
        <span class="truncate font-medium">{{ kindLabel(job.kind) }}</span>
        <span class="text-sm text-fg-secondary">
          {{ STATE_LABELS[job.state] }}<template v-if="progress.step || progress.message">{{ t("common.listSeparator") }}{{ progress.message ?? progress.step }}</template>
        </span>
        <span
          v-if="progress.percent !== undefined"
          role="progressbar"
          :aria-label="t('jobs.progressLabel', { kind: kindLabel(job.kind) })"
          :aria-valuenow="Math.round(progress.percent)"
          aria-valuemin="0"
          aria-valuemax="100"
          class="mt-1 block h-1 w-full overflow-hidden rounded-full bg-sunken"
        >
          <span
            class="block h-full bg-progress-solid"
            :style="{ width: `${Math.min(100, Math.max(0, progress.percent))}%` }"
          />
        </span>
      </div>
      <div class="flex shrink-0 gap-1">
        <Button
          as-child
          variant="ghost"
          size="sm"
        >
          <RouterLink
            :to="`/activity/jobs/${job.job_id}`"
            @click="emit('open')"
          >
            {{ t("common.open") }}
          </RouterLink>
        </Button>
        <Button
          v-if="job.state !== 'cancelling' && !confirming"
          variant="ghost"
          size="sm"
          @click="confirming = true"
        >
          {{ t("common.cancelEllipsis") }}
        </Button>
      </div>
    </div>
    <ConfirmBar
      v-if="confirming"
      :message="t('jobs.cancelConfirm')"
      :confirm-label="t('common.cancelJob')"
      :cancel-label="t('common.keepRunning')"
      tone="danger"
      :busy="busy"
      @confirm="cancel"
      @cancel="confirming = false"
    />
    <ErrorExplanation
      v-if="error"
      :error="error"
      :context="t('jobs.cancelFailed')"
      compact
    />
  </li>
</template>
