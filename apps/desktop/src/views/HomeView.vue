<script setup lang="ts">
// Placeholder home. The home screen (attention list, running jobs, recent deployments, next
// actions) is E09-09.
import { storeToRefs } from "pinia";
import { useI18n } from "vue-i18n";
import EngineStatusLine from "../components/EngineStatus.vue";
import { useEngineStore } from "../stores/engine";

const { status } = storeToRefs(useEngineStore());
const { t } = useI18n();
</script>

<template>
  <div class="flex flex-col gap-3 p-10">
    <h1 class="text-xl">
      {{ t("nav.home.title") }}
    </h1>
    <p class="font-heading text-lg text-fg-secondary">
      {{ t("app.tagline") }}
    </p>
    <EngineStatusLine :status="status" />
  </div>
</template>
