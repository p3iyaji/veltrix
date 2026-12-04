<script setup lang="ts">
// One job (job.get), live through job/<id>: its state, its last progress, and the actions it
// allows. Run and deployment screens replace it for those kinds (E12, E29).
import type { Event, Job } from "@veltrix/ipc-types";
import { computed, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { Button } from "@/components/ui/button";
import { useTopic } from "@/composables/useTopic";
import { engine } from "@/ipc";
import { STATE_LABELS, isActive, kindLabel } from "@/lib/jobs";
import { fullTime, timeAgo } from "@/lib/time";
import { useNotificationsStore } from "@/stores/notifications";

const route = useRoute();
const id = computed(() => String(route.params.id));
const job = ref<Job>();
const progress = ref<string>();
const error = ref<string>();
const notifications = useNotificationsStore();

async function load() {
  error.value = undefined;
  try {
    job.value = (await engine.call("job.get", { job_id: id.value })).job;
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e);
  }
}
watch(id, load, { immediate: true });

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
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="flex max-w-3xl flex-col gap-6 p-10">
    <div
      v-if="error"
      role="alert"
      class="rounded-lg bg-danger-bg px-4 py-3 text-danger"
    >
      {{ error }}
    </div>
    <template v-if="job">
      <div class="flex flex-col gap-1">
        <p class="font-mono text-sm text-fg-secondary">
          {{ job.job_id }}
        </p>
        <h1 class="text-xl">
          {{ kindLabel(job.kind) }}
        </h1>
        <p
          role="status"
          class="text-fg-secondary"
        >
          {{ STATE_LABELS[job.state] }}<span v-if="progress"> · {{ progress }}</span>
        </p>
      </div>
      <dl class="grid grid-cols-[10rem_1fr] gap-x-4 gap-y-2">
        <dt class="text-fg-secondary">
          Created
        </dt>
        <dd :title="fullTime(new Date(job.created_at))">
          {{ timeAgo(new Date(job.created_at)) }}
        </dd>
        <template v-if="job.finished_at">
          <dt class="text-fg-secondary">
            Finished
          </dt>
          <dd :title="fullTime(new Date(job.finished_at))">
            {{ timeAgo(new Date(job.finished_at)) }}
          </dd>
        </template>
        <dt class="text-fg-secondary">
          Attempt
        </dt>
        <dd>{{ job.attempt }} of {{ job.max_attempts }}</dd>
      </dl>
      <div class="flex gap-3">
        <Button
          v-if="job.state === 'interrupted'"
          :disabled="busy"
          @click="act('resume')"
        >
          Resume
        </Button>
        <Button
          v-if="job.state === 'interrupted' || (isActive(job.state) && job.state !== 'cancelling')"
          variant="secondary"
          :disabled="busy"
          @click="act('cancel')"
        >
          Cancel job
        </Button>
      </div>
    </template>
  </div>
</template>
