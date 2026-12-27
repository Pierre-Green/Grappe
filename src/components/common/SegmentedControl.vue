<script setup lang="ts" generic="T extends string">
// Choix exclusif entre deux à quatre vues.
defineProps<{ options: { value: T; label: string }[]; label: string }>();
const model = defineModel<T>({ required: true });
</script>

<template>
  <div role="group" :aria-label="label" class="flex rounded-lg bg-muted p-0.5 text-xs">
    <button
      v-for="o in options"
      :key="o.value"
      type="button"
      class="flex-1 rounded-md px-2.5 py-1 whitespace-nowrap focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
      :class="model === o.value ? 'bg-background font-medium text-foreground shadow-xs' : 'text-muted-foreground hover:text-foreground'"
      :aria-pressed="model === o.value"
      @click="model = o.value"
    >
      {{ o.label }}
    </button>
  </div>
</template>
