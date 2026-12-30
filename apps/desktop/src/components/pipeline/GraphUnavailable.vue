<script setup lang="ts">
// Shown in place of the graph when its code couldn't be loaded (after retries), instead of an
// empty box. The list view shows the same stages.
import { useI18n } from "vue-i18n";

const { t } = useI18n();
</script>

<template>
  <p
    role="alert"
    class="p-4 text-sm text-fg-secondary"
    data-graph-unavailable
  >
    {{ t("pipeline.graphUnavailable") }}
  </p>
</template>
