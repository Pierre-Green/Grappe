<script setup lang="ts">
// Dans la fenêtre principale : des GLL ou des graines déjà importés ont été mis à jour.
import { computed, onMounted } from "vue";
import { useStorage } from "@vueuse/core";
import { Button } from "@/components/ui/button";
import { useOnline, useOnlineSync } from "@/composables/useOnline";
import { api } from "@/lib/api";

const { outdated, refresh } = useOnline();
/** Ce qu'on a remis à plus tard : on n'en reparle qu'à la version suivante. */
const later = useStorage<string[]>("gll-plus-tard", []);
const fresh = computed(() => outdated.value.filter((f) => !later.value.includes(f.sha256)));
const names = computed(() => fresh.value.map((f) => f.name).join(", "));
onMounted(() => void refresh(true));
useOnlineSync();
</script>

<template>
  <div v-if="fresh.length > 0" role="status" class="flex shrink-0 items-center gap-3 border-b border-border bg-card px-4 py-2 text-xs">
    <p class="min-w-0 flex-1 truncate" :title="names">
      <span class="font-semibold">{{ fresh.length > 1 ? `${fresh.length} fichiers que tu utilises ont été mis à jour` : "Un fichier que tu utilises a été mis à jour" }}</span> : {{ names }}
    </p>
    <Button size="xs" @click="api.openLibrary('online')">Voir</Button>
    <Button size="xs" variant="ghost" @click="later = [...new Set([...later, ...fresh.map((f) => f.sha256)])]">Plus tard</Button>
  </div>
</template>
