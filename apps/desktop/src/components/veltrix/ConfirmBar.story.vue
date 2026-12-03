<script setup lang="ts">
import { ref } from "vue";
import ConfirmBar from "./ConfirmBar.vue";

const answer = ref("");
</script>

<template>
  <div class="flex flex-col gap-3">
    <ConfirmBar
      message="Discard your changes to the pipeline?"
      confirm-label="Discard"
      tone="danger"
      :autofocus="false"
      @confirm="answer = 'Discarded'"
      @cancel="answer = 'Kept'"
    />
    <ConfirmBar
      message="Re-run the 3 failed tests?"
      confirm-label="Re-run"
      :autofocus="false"
      @confirm="answer = 'Re-running'"
      @cancel="answer = 'Not re-run'"
    />
    <ConfirmBar
      message="Removing the draft…"
      confirm-label="Remove"
      tone="danger"
      busy
      :autofocus="false"
    />
    <p
      class="text-sm text-fg-secondary"
      aria-live="polite"
    >
      {{ answer }}
    </p>
  </div>
</template>
