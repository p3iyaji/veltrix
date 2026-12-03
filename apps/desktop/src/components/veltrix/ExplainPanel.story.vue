<script setup lang="ts">
import ExplainPanel from "./ExplainPanel.vue";
</script>

<template>
  <div class="flex max-w-2xl flex-col gap-3">
    <ExplainPanel docs-url="https://example.com/guides/databases">
      VELTRIX will run the database next to your app on your server.
      <template #more>
        <p>
          The database runs in its own container with a volume for its data. Backups are
          taken before every deployment that updates the database.
        </p>
      </template>
    </ExplainPanel>
    <ExplainPanel title="Why production needs your confirmation">
      Changes to production are shown to you first, and you confirm them on this computer.
    </ExplainPanel>
  </div>
</template>
