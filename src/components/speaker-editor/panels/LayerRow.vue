<script setup lang="ts">
// Une ligne de la liste : montrer ou cacher, choisir.
import { EyeIcon, EyeOffIcon, TriangleAlertIcon } from "@lucide/vue";
defineProps<{ name: string; hint?: string; selected?: boolean; warning?: boolean }>();
const shown = defineModel<boolean | undefined>("shown", { default: undefined });
const emit = defineEmits<{ select: [] }>();
</script>

<template>
  <div class="flex items-center gap-1 rounded-md pr-1 text-sm hover:bg-accent" :class="selected ? 'bg-accent text-accent-foreground' : ''">
    <button class="flex min-w-0 flex-1 items-baseline gap-2 px-2 py-1 text-left" @click="emit('select')">
      <span class="min-w-0 flex-1 truncate" :class="shown === false ? 'text-muted-foreground' : ''">{{ name }}</span>
      <TriangleAlertIcon v-if="warning" class="size-3.5 shrink-0 self-center text-status-alarm" aria-label="À corriger" />
      <span class="shrink-0 text-xs text-muted-foreground tabular-nums">{{ hint }}</span>
    </button>
    <button
      v-if="shown !== undefined" class="rounded p-1 text-muted-foreground hover:text-foreground"
      :aria-label="`Afficher : ${name}`" :aria-pressed="shown" @click="shown = !shown"
    >
      <component :is="shown ? EyeIcon : EyeOffIcon" class="size-3.5" />
    </button>
  </div>
</template>
