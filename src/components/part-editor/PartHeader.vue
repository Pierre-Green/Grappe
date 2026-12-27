<script setup lang="ts">
// Le bandeau d'un éditeur : la pièce, son état, et ce qu'on peut en faire.
import HistoryButtons from "@/components/common/HistoryButtons.vue";
import SaveStatus from "@/components/common/SaveStatus.vue";
import { Button } from "@/components/ui/button";
import type { SaveStatus as Status } from "@/composables/useAutosave";

defineProps<{ name?: string; status: Status; readonly: boolean }>();
const emit = defineEmits<{ duplicate: [] }>();
</script>

<template>
  <header class="flex shrink-0 items-center gap-3 border-b border-border bg-card px-4 py-2">
    <h1 class="truncate text-sm font-semibold">{{ name }}</h1>
    <template v-if="readonly">
      <span class="shrink-0 rounded-full border border-border px-2 py-0.5 text-xs text-muted-foreground" title="Une mise à jour du logiciel peut changer cette pièce.">Fourni avec le logiciel</span>
      <Button size="xs" variant="outline" @click="emit('duplicate')">Dupliquer pour modifier</Button>
    </template>
    <SaveStatus v-if="!readonly || status !== 'saved'" :status="status" />
    <slot />
    <div class="ml-auto flex items-center gap-1"><slot name="actions" /></div>
    <HistoryButtons />
    <slot name="end" />
  </header>
</template>
