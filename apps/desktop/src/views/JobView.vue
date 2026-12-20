<script setup lang="ts">
// One job (job.get), live through job/<id>: its state, its last progress, and the actions it
// allows. Run and deployment screens replace it for those kinds (E12, E29).
import type { Event, Job } from "@veltrix/ipc-types";
import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute } from "vue-router";
import { Button } from "@/components/ui/button";
import ErrorExplanation from "@/components/veltrix/ErrorExplanation.vue";
import LogViewer from "@/components/veltrix/LogViewer.vue";
import { useTopic } from "@/composables/useTopic";
import { engine } from "@/ipc";
import { STATE_LABELS, isActive, kindLabel } from "@/lib/jobs";
import { fullTime, timeAgo } from "@/lib/time";
import { useAnnouncer } from "@/lib/announcer";
import { useNotificationsStore } from "@/stores/notifications";

const route = useRoute();
const id = computed(() => String(route.params.id));
const job = ref<Job>();
const progress = ref<string>();
const error = ref<unknown>();
const failed = ref<string>();
const notifications = useNotificationsStore();
const { t } = useI18n();

async function load() {
  error.value = undefined;
  try {
    job.value = (await engine.call("job.get", { job_id: id.value })).job;
  } catch (e) {
    error.value = e;
    failed.value = t("job.loadFailed");
  }
}
watch(id, load, { immediate: true });

// The job's state is announced when it changes (throttled per job), not its progress.
const { announce } = useAnnouncer(() => `job:${id.value}`);
watch(
  () => job.value?.state,
  (now, before) => {
    if (now && before && now !== before) announce(t("job.stateChanged", { state: STATE_LABELS[now] }));
  },
);

useTopic(
  () => `job/${id.value}`,
  (e: Event) => {
    if (e.type === "state") void load();
    if (e.type === "progress") {
      const d = e.data as { step?: string; percent?: number; message?: string };
      progress.value = [d.step, d.message, d.percent !== undefined ? `${d.percent}%` : undefined]
        .filter(Boolean)
        .join(" · ");
    }
  },
);

const busy = ref(false);
async function act(what: "cancel" | "resume") {
  busy.value = true;
  try {
    if (what === "resume") await notifications.resume(id.value);
    else await notifications.cancel(id.value);
    await load();
  } catch (e) {
    error.value = e;
    failed.value = what === "resume" ? t("job.resumeFailed") : t("job.cancelFailed");
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="flex max-w-3xl flex-col gap-6 p-10">
    <ErrorExplanation
      v-if="error"
      :error="error"
      :context="failed"
    />
    <template v-if="job">
      <div class="flex flex-col gap-1">
        <p class="font-mono text-sm text-fg-secondary">
          {{ job.job_id }}
        </p>
        <h1 class="text-xl">
          {{ kindLabel(job.kind) }}
        </h1>
        <p class="text-fg-secondary">
          {{ STATE_LABELS[job.state] }}<span v-if="progress">{{ t("common.listSeparator") }}{{ progress }}</span>
        </p>
      </div>
      <dl class="grid grid-cols-[10rem_1fr] gap-x-4 gap-y-2">
        <dt class="text-fg-secondary">
          {{ t("job.created") }}
        </dt>
        <dd>
          <time
            :datetime="job.created_at"
            :title="fullTime(new Date(job.created_at))"
          >{{ timeAgo(new Date(job.created_at)) }}</time>
        </dd>
        <template v-if="job.finished_at">
          <dt class="text-fg-secondary">
            {{ t("job.finished") }}
          </dt>
          <dd>
            <time
              :datetime="job.finished_at"
              :title="fullTime(new Date(job.finished_at))"
            >{{ timeAgo(new Date(job.finished_at)) }}</time>
          </dd>
        </template>
        <dt class="text-fg-secondary">
          {{ t("job.attempt") }}
        </dt>
        <dd>{{ t("job.attemptOf", { attempt: job.attempt, max: job.max_attempts }) }}</dd>
      </dl>
      <div class="flex gap-3">
        <Button
          v-if="job.state === 'interrupted'"
          :disabled="busy"
          @click="act('resume')"
        >
          {{ t("common.resume") }}
        </Button>
        <Button
          v-if="job.state === 'interrupted' || (isActive(job.state) && job.state !== 'cancelling')"
          variant="secondary"
          :disabled="busy"
          @click="act('cancel')"
        >
          {{ t("common.cancelJob") }}
        </Button>
      </div>
      <section
        aria-labelledby="job-log"
        class="flex flex-col gap-2"
      >
        <h2
          id="job-log"
          class="text-md font-medium"
        >
          {{ t("log.title") }}
        </h2>
        <LogViewer
          :key="job.job_id"
          :job-id="job.job_id"
          :file-name="`veltrix-${job.kind.replace(/\./g, '-')}`"
          :failed="job.state === 'failed'"
        />
      </section>
    </template>
  </div>
</template>
