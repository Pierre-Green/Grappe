<script setup lang="ts">
import type { OnlineSource } from "@/lib/types";
import { SOURCES } from "./onlineSources";

defineProps<{ source: OnlineSource }>();
</script>

<template>
  <span
    class="shrink-0 rounded border px-1.5 text-xs font-medium" :class="source === 'grain' ? 'border-primary text-primary' : 'border-border text-muted-foreground'"
    :title="SOURCES[source].detail"
  >{{ SOURCES[source].label }}</span>
</template>
