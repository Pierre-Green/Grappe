<script setup lang="ts">
// Annuler et rétablir, pour la page affichée.
import { Redo2Icon, Undo2Icon } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { useActiveHistory } from "@/composables/useHistory";

const history = useActiveHistory();
const modifier = navigator.userAgent.includes("Mac") ? "⌘" : "Ctrl+";
</script>

<template>
  <div v-if="history" class="flex gap-1">
    <Button
      size="icon-sm" variant="ghost" aria-label="Annuler" :title="`Annuler (${modifier}Z)`"
      :disabled="!history.canUndo.value" @click="history.undo"
    >
      <Undo2Icon />
    </Button>
    <Button
      size="icon-sm" variant="ghost" aria-label="Rétablir" :title="`Rétablir (${modifier}Y)`"
      :disabled="!history.canRedo.value" @click="history.redo"
    >
      <Redo2Icon />
    </Button>
  </div>
</template>
