<script setup lang="ts">
// A field's findings from checking the draft (pipeline.validate; E21-03), under the field.
defineProps<{ id: string; problems?: { severity: string; message: string; rule: string }[] }>();
</script>

<template>
  <ul
    v-if="problems?.length"
    :id="`${id}-problems`"
    class="flex flex-col gap-0.5 text-xs"
    data-problems
  >
    <li
      v-for="(p, i) in problems"
      :key="i"
      :class="p.severity === 'error' ? 'text-danger' : 'text-fg-secondary'"
      :data-rule="p.rule"
    >
      {{ p.message }}
    </li>
  </ul>
</template>
