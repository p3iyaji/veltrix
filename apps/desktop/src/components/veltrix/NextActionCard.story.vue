<script setup lang="ts">
import NextActionCard from "./NextActionCard.vue";
import StatusBadge from "./StatusBadge.vue";
</script>

<template>
  <div class="flex flex-col gap-4">
    <NextActionCard
      title="Promote release #42 to production"
      action-label="Review and promote…"
      production
    >
      <ul
        aria-label="Readiness for production"
        class="flex flex-wrap gap-2"
      >
        <li>
          <StatusBadge
            status="passed"
            label="Tests passed"
          />
        </li>
        <li>
          <StatusBadge
            status="passed"
            label="Server ready"
          />
        </li>
        <li>
          <StatusBadge
            status="warning"
            label="1 migration to review"
          />
        </li>
      </ul>
    </NextActionCard>
    <NextActionCard
      title="Add a server"
      description="Staging needs a server before your first deployment."
      action-label="Add a server"
    />
  </div>
</template>
