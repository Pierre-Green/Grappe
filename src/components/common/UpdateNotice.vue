<script setup lang="ts">
// Une version plus récente, ou la réponse à « Rechercher les mises à jour… ».
import { computed, onMounted, ref } from "vue";
import { Button } from "@/components/ui/button";
import { useUpdate } from "@/composables/useUpdate";

const { step, release, progress, error, busy, check, install, dismiss } = useUpdate();
const detailed = ref(false);
const text = computed(() => {
  switch (step.value) {
    case "checking": return "Recherche d'une mise à jour…";
    case "current": return "Grappe est à jour.";
    case "available": return `Grappe ${release.value?.version} est disponible.`;
    case "downloading": return `Téléchargement de Grappe ${release.value?.version} : ${Math.round(progress.value * 100)} %`;
    case "installing": return "Enregistrement et installation. Grappe va redémarrer.";
    default: return "";
  }
});
onMounted(() => void check());
</script>

<template>
  <div v-if="step !== 'idle' || error" role="status" class="flex shrink-0 items-start gap-3 border-b border-border bg-card px-4 py-2 text-xs">
    <div class="min-w-0 flex-1">
      <p v-if="text" class="py-1 font-semibold">{{ text }}</p>
      <p v-if="error" role="alert" class="py-1 wrap-anywhere text-destructive select-text">{{ error }}</p>
      <p v-if="detailed && release?.notes" class="mt-1 max-h-40 overflow-y-auto whitespace-pre-line text-muted-foreground select-text">{{ release.notes }}</p>
    </div>
    <template v-if="step === 'available'">
      <Button v-if="release?.notes" size="xs" variant="ghost" :aria-expanded="detailed" @click="detailed = !detailed">Ce qui change</Button>
      <Button size="xs" @click="install">Installer et redémarrer</Button>
    </template>
    <Button v-if="!busy" size="xs" variant="ghost" @click="dismiss">{{ step === "available" ? "Plus tard" : "Masquer" }}</Button>
  </div>
</template>
