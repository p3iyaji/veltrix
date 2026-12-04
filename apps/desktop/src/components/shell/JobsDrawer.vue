<script setup lang="ts">
// The jobs drawer (UX §4): every unfinished job with live progress. It stays with the shell,
// so jobs carry on whatever screen is open (P6).
import { LoaderCircle } from "@lucide/vue";
import { storeToRefs } from "pinia";
import { useI18n } from "vue-i18n";
import { RouterLink } from "vue-router";
import { Sheet, SheetContent, SheetDescription, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { useJobsStore } from "@/stores/jobs";
import { useShellStore } from "@/stores/shell";
import JobRow from "./JobRow.vue";

const jobs = useJobsStore();
const { active, count } = storeToRefs(jobs);
const { jobsOpen: open } = storeToRefs(useShellStore());
const { t } = useI18n();
</script>

<template>
  <Sheet v-model:open="open">
    <SheetTrigger as-child>
      <button
        type="button"
        data-shell="jobs"
        :aria-label="t('shell.jobs.buttonLabel', { count })"
        :class="count ? 'border-progress/40 bg-progress-bg text-progress' : 'bg-raised text-fg-secondary'"
        class="inline-flex h-8 items-center gap-2 rounded-md border px-3 text-sm font-medium"
      >
        <LoaderCircle
          :class="{ 'animate-spin': count }"
          class="size-4"
          aria-hidden="true"
        />
        <span aria-hidden="true">{{ t("shell.jobs.button", { count }) }}</span>
      </button>
    </SheetTrigger>
    <SheetContent class="w-96 sm:max-w-md">
      <SheetHeader>
        <SheetTitle>{{ t("shell.jobs.title") }}</SheetTitle>
        <SheetDescription>{{ t("shell.jobs.description", { count }) }}</SheetDescription>
      </SheetHeader>
      <ul
        v-if="count"
        :aria-label="t('shell.jobs.listLabel')"
        class="flex flex-col overflow-y-auto px-4"
      >
        <JobRow
          v-for="job in active"
          :key="job.job_id"
          :job="job"
          @open="open = false"
        />
      </ul>
      <p
        v-else
        class="px-4 text-fg-secondary"
      >
        {{ t("shell.jobs.empty") }}
      </p>
      <RouterLink
        to="/activity"
        class="mt-auto px-4 pb-4 text-link underline-offset-4 hover:underline"
        @click="open = false"
      >
        {{ t("shell.jobs.allActivity") }}
      </RouterLink>
    </SheetContent>
  </Sheet>
</template>
