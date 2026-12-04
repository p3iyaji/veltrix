<script setup lang="ts">
// Home (UX S-02, W-1; E09-09): what needs the user now, what's running, recent deployments,
// and what to do next. The attention list comes from stores/attention.ts, which later epics
// give more sources (approvals, runs, certificates, the catalogue).
import { CircleX, Info, TriangleAlert, X } from "@lucide/vue";
import { storeToRefs } from "pinia";
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { RouterLink, useRouter } from "vue-router";
import JobRow from "@/components/shell/JobRow.vue";
import { Button } from "@/components/ui/button";
import NextActionCard from "@/components/veltrix/NextActionCard.vue";
import { fullTime, timeAgo } from "@/lib/time";
import { useAttentionStore, type AttentionAction, type AttentionItem } from "@/stores/attention";
import { useEngineStore } from "@/stores/engine";
import { useJobsStore } from "@/stores/jobs";

const { t } = useI18n();
const router = useRouter();
const attention = useAttentionStore();
const { items } = storeToRefs(attention);
const { active } = storeToRefs(useJobsStore());
const engineStore = useEngineStore();

const looks = {
  danger: { icon: CircleX, class: "text-danger" },
  warning: { icon: TriangleAlert, class: "text-warning" },
  info: { icon: Info, class: "text-info" },
} as const;

const busy = ref<string>();
const errors = ref<Record<string, string>>({});
async function act(item: AttentionItem, action: AttentionAction) {
  if (action.to) {
    await router.push(action.to);
    return;
  }
  if (!action.run) return;
  busy.value = item.id;
  delete errors.value[item.id];
  try {
    await action.run();
  } catch (e) {
    errors.value[item.id] = e instanceof Error ? e.message : String(e);
  } finally {
    busy.value = undefined;
  }
}
</script>

<template>
  <div class="flex max-w-4xl flex-col gap-8 p-10">
    <h1 class="text-2xl">
      {{ t("nav.home.title") }}
    </h1>

    <p
      v-if="engineStore.level === 'outside'"
      role="note"
      class="rounded-lg bg-info-bg px-4 py-3"
    >
      {{ t("home.outside") }}
    </p>

    <template v-else>
      <!-- No projects yet (UX S-02 empty state): projects arrive with E11. -->
      <NextActionCard
        :title="t('home.next.firstProject.title')"
        :description="t('home.next.firstProject.text')"
        :action-label="t('home.next.firstProject.action')"
        @action="router.push({ name: 'projects' })"
      />

      <section
        class="flex flex-col gap-3"
        aria-labelledby="attention"
        data-home="attention"
      >
        <h2
          id="attention"
          class="text-lg"
        >
          {{ t("home.attention.title") }}
        </h2>
        <ul
          v-if="items.length"
          class="flex flex-col divide-y divide-border rounded-lg border border-border bg-raised"
        >
          <li
            v-for="item in items"
            :key="item.id"
            :data-attention="item.id"
            class="flex gap-3 px-5 py-4 compact:py-2.5"
          >
            <component
              :is="looks[item.tone].icon"
              :class="looks[item.tone].class"
              class="mt-0.5 size-4 shrink-0"
              aria-hidden="true"
            />
            <div class="flex min-w-0 flex-1 flex-col gap-1">
              <p class="font-medium">
                {{ item.title }}
              </p>
              <p
                v-if="item.detail"
                class="text-sm text-fg-secondary"
              >
                {{ item.detail }}
              </p>
              <time
                v-if="item.at"
                class="text-xs text-fg-secondary"
                :datetime="item.at.toISOString()"
                :title="fullTime(item.at)"
              >{{ timeAgo(item.at) }}</time>
              <p
                v-if="errors[item.id]"
                role="alert"
                class="text-sm text-danger"
              >
                {{ errors[item.id] }}
              </p>
            </div>
            <div class="flex shrink-0 flex-wrap items-start justify-end gap-2">
              <Button
                v-for="action in item.actions"
                :key="action.label"
                size="sm"
                :variant="action.primary ? 'default' : 'ghost'"
                :disabled="busy === item.id"
                @click="act(item, action)"
              >
                {{ action.label }}
              </Button>
              <button
                v-if="item.dismissible"
                type="button"
                :aria-label="t('common.dismiss', { title: item.title })"
                class="flex size-8 items-center justify-center rounded-sm text-fg-secondary hover:bg-selected hover:text-fg"
                @click="attention.dismiss(item.id)"
              >
                <X
                  class="size-4"
                  aria-hidden="true"
                />
              </button>
            </div>
          </li>
        </ul>
        <p
          v-else
          class="text-fg-secondary"
        >
          {{ t("home.attention.empty") }}
        </p>
      </section>

      <section
        class="flex flex-col gap-3"
        aria-labelledby="running"
        data-home="running"
      >
        <h2
          id="running"
          class="text-lg"
        >
          {{ t("home.running.title") }}
        </h2>
        <ul
          v-if="active.length"
          class="flex flex-col rounded-lg border border-border bg-raised px-5"
        >
          <JobRow
            v-for="job in active"
            :key="job.job_id"
            :job="job"
          />
        </ul>
        <p
          v-else
          class="text-fg-secondary"
        >
          {{ t("home.running.empty") }}
        </p>
      </section>

      <section
        class="flex flex-col gap-3"
        aria-labelledby="deployments"
        data-home="deployments"
      >
        <h2
          id="deployments"
          class="text-lg"
        >
          {{ t("home.deployments.title") }}
        </h2>
        <p class="text-fg-secondary">
          {{ t("home.deployments.empty") }}
        </p>
        <RouterLink
          to="/activity"
          class="self-start text-link underline-offset-4 hover:underline"
        >
          {{ t("shell.jobs.allActivity") }}
        </RouterLink>
      </section>
    </template>
  </div>
</template>
