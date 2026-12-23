<script setup lang="ts">
// The status of a schedule trigger (Engine Spec §13; E23-04, owner decisions 2026-12-23): its
// next run in local time, the last run it started, and how many runs it missed while VELTRIX
// or the computer was off. The engine reads the pipeline committed at HEAD, so a schedule only
// in the draft says so.
import type { TriggerStatusResult } from "@veltrix/ipc-types";
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { engine } from "@/ipc";
import { fullTime, timeAgo } from "@/lib/time";

const props = defineProps<{
  projectId: string;
  cron: string;
  reference?: string;
}>();
const { t } = useI18n();

const status = ref<TriggerStatusResult>();
onMounted(async () => {
  try {
    status.value = await engine.call("trigger.status", {}, { project_id: props.projectId });
  } catch {
    status.value = undefined;
  }
});

const key = computed(() => {
  const cron = props.cron.trim().split(/\s+/).join(" ");
  const ref = props.reference || "HEAD";
  return ref === "HEAD" ? `schedule:${cron}` : `schedule:${cron} @${ref}`;
});
const mine = computed(() => status.value?.schedules.find((s) => s.key === key.value));
</script>

<template>
  <div
    v-if="status"
    class="flex flex-col gap-2 rounded-md bg-muted/40 p-2"
    data-section="schedule-status"
  >
    <p
      v-if="!mine"
      class="text-xs text-muted-foreground"
      data-not-scheduled
    >
      {{ t("pipeline.schedule.notYet") }}
    </p>
    <dl
      v-else
      class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs"
    >
      <dt class="text-muted-foreground">
        {{ t("pipeline.schedule.next") }}
      </dt>
      <dd data-next-run>
        <time
          v-if="mine.next_run_at"
          :datetime="mine.next_run_at"
          :title="fullTime(new Date(mine.next_run_at))"
        >{{ fullTime(new Date(mine.next_run_at)) }}</time>
        <span v-else>{{ t("pipeline.schedule.never") }}</span>
      </dd>
      <template v-if="mine.last_run_at">
        <dt class="text-muted-foreground">
          {{ t("pipeline.schedule.last") }}
        </dt>
        <dd data-last-run>
          <time
            :datetime="mine.last_run_at"
            :title="fullTime(new Date(mine.last_run_at))"
          >{{ timeAgo(new Date(mine.last_run_at)) }}</time>
        </dd>
      </template>
      <template v-if="mine.missed">
        <dt class="text-muted-foreground">
          {{ t("pipeline.schedule.missedLabel") }}
        </dt>
        <dd data-missed>
          {{ t("pipeline.schedule.missed", { count: mine.missed }) }}
        </dd>
      </template>
    </dl>
  </div>
</template>
