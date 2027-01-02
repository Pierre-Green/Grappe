<script setup lang="ts">
// L'application gardait des projets sans fichier. Chacun en a reçu un au lancement : on dit où.
import { computed } from "vue";
import { Button } from "@/components/ui/button";
import { fileName } from "../composables/useProject";
import { useProjectContext } from "../context";

const { moved, unmoved } = useProjectContext().project;
const folder = computed(() => moved.value[0]?.replace(/[/\\][^/\\]*$/, ""));
function close() {
  moved.value = [];
  unmoved.value = [];
}
</script>

<template>
  <div v-if="moved.length > 0 || unmoved.length > 0" role="status" class="flex max-w-xl items-start gap-3 rounded-lg border border-border bg-card p-3 text-xs shadow-lg">
    <div class="min-w-0 flex-1">
      <template v-if="moved.length > 0">
        <p class="font-semibold">{{ moved.length > 1 ? "Tes projets sans fichier ont maintenant chacun le leur" : "Ton projet sans fichier a maintenant le sien" }}</p>
        <p class="mt-1 wrap-anywhere text-muted-foreground">{{ moved.map(fileName).join(", ") }}. Dans <span class="select-text">{{ folder }}</span>, et dans Fichier › Projets récents.</p>
      </template>
      <template v-if="unmoved.length > 0">
        <p class="font-semibold text-status-warn">Des projets sans fichier n'ont pas pu être écrits. Rien n'est perdu : Grappe réessaiera au prochain lancement.</p>
        <p v-for="p in unmoved" :key="p" class="mt-1 wrap-anywhere text-muted-foreground">{{ p }}</p>
      </template>
    </div>
    <Button size="xs" variant="ghost" @click="close">Fermer</Button>
  </div>
</template>
