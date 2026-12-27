<script setup lang="ts">
import type { SaveStatus } from "@/composables/useAutosave";

defineProps<{ status: SaveStatus }>();
const LABEL = { saved: "Enregistré", pending: "Enregistrement…", error: "Non enregistré" };
</script>

<template>
  <span class="text-xs" :class="status === 'error' ? 'text-destructive' : 'text-muted-foreground'">
    {{ LABEL[status] }}
  </span>
</template>
