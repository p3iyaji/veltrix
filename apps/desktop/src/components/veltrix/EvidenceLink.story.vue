<script setup lang="ts">
import { ref } from "vue";
import EvidenceLink from "./EvidenceLink.vue";

const last = ref("");
</script>

<template>
  <div class="flex flex-col gap-3">
    <p>
      MySQL, because <EvidenceLink
        path="config/database.php"
        :line="18"
        @open="last = `${$event.path}:${$event.line}`"
      /> sets
      <code>mysql</code> as the default connection and <EvidenceLink
        path=".env.example"
        @open="last = $event.path"
      /> names a MySQL host.
    </p>
    <p class="max-w-64">
      <EvidenceLink
        path="resources/js/components/checkout/PaymentMethodSelector.vue"
        :line="214"
      />
    </p>
    <p
      class="text-sm text-fg-secondary"
      aria-live="polite"
    >
      {{ last ? `Would open ${last}` : "Choose a file to open." }}
    </p>
  </div>
</template>
