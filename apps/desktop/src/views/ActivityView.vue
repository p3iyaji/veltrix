<script setup lang="ts">
// Activity (UX S-23; E09-11): every job, and the audit log. The tab is in the URL
// (?tab=audit), so it can be linked to and survives going back.
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { useRoute, useRouter } from "vue-router";
import AuditLog from "@/components/activity/AuditLog.vue";
import JobsList from "@/components/activity/JobsList.vue";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useEngineStore } from "@/stores/engine";

const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const engineStore = useEngineStore();

const tab = computed({
  get: () => (route.query.tab === "audit" ? "audit" : "jobs"),
  set: (value: string) => void router.replace({ query: value === "audit" ? { tab: "audit" } : {} }),
});
</script>

<template>
  <div class="flex max-w-5xl flex-col gap-6 p-10">
    <div class="flex flex-col gap-1">
      <h1 class="text-2xl">
        {{ t("nav.activity.title") }}
      </h1>
      <p class="text-fg-secondary">
        {{ t("nav.activity.purpose") }}
      </p>
    </div>

    <p
      v-if="engineStore.level === 'outside'"
      role="note"
      class="rounded-lg bg-info-bg px-4 py-3"
    >
      {{ t("activity.outside") }}
    </p>
    <p
      v-else-if="engineStore.status.state !== 'connected'"
      role="status"
      class="text-fg-secondary"
    >
      {{ t("settings.page.waiting") }}
    </p>

    <Tabs
      v-else
      v-model="tab"
    >
      <TabsList>
        <TabsTrigger
          value="jobs"
          data-tab="jobs"
        >
          {{ t("activity.tabs.jobs") }}
        </TabsTrigger>
        <TabsTrigger
          value="audit"
          data-tab="audit"
        >
          {{ t("activity.tabs.audit") }}
        </TabsTrigger>
      </TabsList>
      <TabsContent
        value="jobs"
        class="pt-4"
      >
        <JobsList />
      </TabsContent>
      <TabsContent
        value="audit"
        class="pt-4"
      >
        <AuditLog />
      </TabsContent>
    </Tabs>
  </div>
</template>
