<script setup lang="ts">
// Un groupe de champs, repliable.
import { ChevronRightIcon } from "@lucide/vue";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";

withDefaults(defineProps<{ title: string; tip?: string; hint?: string; open?: boolean; disabled?: boolean }>(), { open: true });
</script>

<template>
  <details :open="open" class="group border-b border-border pb-4 last:border-0">
    <summary class="flex cursor-pointer list-none items-center gap-1 rounded text-sm font-semibold focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none">
      <ChevronRightIcon class="size-3.5 text-muted-foreground transition-transform group-open:rotate-90" />
      {{ title }}
      <InfoTip v-if="tip" :text="tip" />
      <span v-if="hint" class="ml-auto text-xs font-normal text-muted-foreground tabular-nums">{{ hint }}</span>
    </summary>
    <fieldset :disabled="disabled" class="mt-3 flex min-w-0 flex-col gap-3"><slot /></fieldset>
  </details>
</template>
