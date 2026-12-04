<script setup lang="ts">
import StatusBadge from "./StatusBadge.vue";
</script>

<template>
  <div class="flex flex-wrap items-center gap-3">
    <StatusBadge status="passed" />
    <StatusBadge status="failed" />
    <StatusBadge status="warning" />
    <StatusBadge status="not_run" />
    <StatusBadge status="unknown" />
    <StatusBadge
      status="passed"
      label="Tests passed"
    />
    <StatusBadge
      status="warning"
      label="1 migration needs review"
    />
  </div>
</template>
