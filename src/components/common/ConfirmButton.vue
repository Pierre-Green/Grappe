<script setup lang="ts">
// Suppression en deux temps : le premier clic demande, le second agit.
import { ref } from "vue";
import { Button } from "@/components/ui/button";

defineProps<{ label?: string; question: string; warning?: string | null }>();
const emit = defineEmits<{ confirm: [] }>();
const asking = ref(false);

function confirm() {
  asking.value = false;
  emit("confirm");
}
</script>

<template>
  <Button v-if="!asking" size="xs" variant="ghost" @click="asking = true">{{ label ?? "Supprimer" }}</Button>
  <span v-else class="flex flex-wrap items-center justify-end gap-1">
    <span v-if="warning" class="text-xs text-status-warn">{{ warning }}</span>
    <Button size="xs" variant="ghost" @click="asking = false">Annuler</Button>
    <Button size="xs" variant="destructive" @click="confirm">{{ question }}</Button>
  </span>
</template>
