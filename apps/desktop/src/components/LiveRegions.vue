<script setup lang="ts">
// The app's two live regions (lib/announcer.ts; UX §13.1): polite for state changes, assertive
// for errors. Always in the page, so announcements made before they change are heard.
import { regions } from "@/lib/announcer";
</script>

<template>
  <div class="sr-only">
    <div
      data-live="polite"
      role="status"
      aria-live="polite"
      aria-atomic="true"
    >
      <p :key="regions.polite.id">
        {{ regions.polite.text }}
      </p>
    </div>
    <div
      data-live="assertive"
      role="alert"
      aria-live="assertive"
      aria-atomic="true"
    >
      <p :key="regions.assertive.id">
        {{ regions.assertive.text }}
      </p>
    </div>
  </div>
</template>
