<script setup lang="ts">
import { LoaderCircleIcon } from "@lucide/vue";

defineProps<{ label: string }>();
</script>

<template>
  <!-- Le délai évite un clignotement quand tout est prêt tout de suite. -->
  <div
    role="status"
    class="flex items-center gap-2.5 rounded-lg border border-border bg-card/95 px-4 py-3 text-sm text-foreground shadow-sm animate-in fade-in-0 delay-200 duration-200 fill-mode-backwards"
  >
    <LoaderCircleIcon class="size-5 animate-spin text-primary" aria-hidden="true" />
    {{ label }}
  </div>
</template>
