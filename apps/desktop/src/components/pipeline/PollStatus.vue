<script setup lang="ts">
// The status of a "New commits on a branch" trigger (Engine Spec §13; E23-03, owner decisions
// 2026-12-23): when it was last checked and will be next, the last error after failures (the
// interval doubles up to an hour), and the last commit seen on each branch, with Check now.
// The engine polls the pipeline committed at HEAD, so a trigger only in the draft says so.
import type { TriggerStatusResult } from "@veltrix/ipc-types";
import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@/components/ui/button";
import { engine } from "@/ipc";
import { toastError } from "@/lib/errors";
import { fullTime, timeAgo } from "@/lib/time";

const props = defineProps<{
  projectId: string;
  remote?: string;
  branches: string[];
}>();
const { t } = useI18n();

const status = ref<TriggerStatusResult>();
const busy = ref(false);

async function load(check = false) {
  busy.value = check;
  try {
    status.value = await engine.call(check ? "trigger.check" : "trigger.status", {}, { project_id: props.projectId });
  } catch (e) {
    if (check) toastError(e, t("pipeline.poll.checkFailed"));
  } finally {
    busy.value = false;
  }
}
onMounted(() => load());

const key = computed(() => `git_poll:${props.remote || "origin"}:${props.branches.join(",")}`);
const mine = computed(() => status.value?.triggers.find((x) => x.key === key.value));
const short = (sha: string | null) => (sha ? sha.slice(0, 7) : "");
</script>

<template>
  <div
    class="flex flex-col gap-2 rounded-md bg-muted/40 p-2"
    data-section="poll-status"
  >
    <p class="text-sm font-medium">
      {{ t("pipeline.poll.title") }}
    </p>
    <template v-if="status">
      <p
        v-if="!mine"
        class="text-xs text-muted-foreground"
        data-not-polled
      >
        {{ t("pipeline.poll.notYet") }}
      </p>
      <template v-else>
        <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs">
          <dt class="text-muted-foreground">
            {{ t("pipeline.poll.lastChecked") }}
          </dt>
          <dd data-last-checked>
            <time
              v-if="mine.last_checked_at"
              :datetime="mine.last_checked_at"
              :title="fullTime(new Date(mine.last_checked_at))"
            >{{ timeAgo(new Date(mine.last_checked_at)) }}</time>
            <span v-else>{{ t("pipeline.poll.never") }}</span>
          </dd>
          <template v-if="mine.next_check_at">
            <dt class="text-muted-foreground">
              {{ t("pipeline.poll.nextCheck") }}
            </dt>
            <dd data-next-check>
              <time
                :datetime="mine.next_check_at"
                :title="fullTime(new Date(mine.next_check_at))"
              >{{ timeAgo(new Date(mine.next_check_at)) }}</time>
            </dd>
          </template>
          <template
            v-for="s in mine.seen"
            :key="s.branch"
          >
            <dt class="font-mono text-muted-foreground">
              {{ s.branch }}
            </dt>
            <dd :data-seen="s.branch">
              <span class="font-mono">{{ short(s.commit) }}</span>
            </dd>
          </template>
        </dl>
        <p
          v-if="mine.last_error"
          class="text-xs text-danger"
          data-poll-error
        >
          {{ t("pipeline.poll.failed", { count: mine.failures, error: mine.last_error }) }}
        </p>
      </template>
      <Button
        variant="outline"
        size="sm"
        class="self-start"
        :disabled="busy"
        data-action="check-now"
        @click="load(true)"
      >
        {{ busy ? t("pipeline.poll.checking") : t("pipeline.poll.checkNow") }}
      </Button>
    </template>
  </div>
</template>
