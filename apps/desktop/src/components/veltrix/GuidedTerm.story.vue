<script setup lang="ts">
import GuidedTerm from "./GuidedTerm.vue";
</script>

<template>
  <div class="flex max-w-2xl flex-col gap-3">
    <p>
      Production is ready when the <GuidedTerm
        id="readiness_report"
        lower
      /> passes. Each <GuidedTerm
        id="migration"
        lower
      /> runs before traffic switches to the new <GuidedTerm
        id="artefact"
        lower
      />.
    </p>
    <p>
      Every server is checked against its <GuidedTerm
        id="host_key"
        lower
      /> before VELTRIX connects. Hover or focus a term to see the other name for it.
    </p>
  </div>
</template>
