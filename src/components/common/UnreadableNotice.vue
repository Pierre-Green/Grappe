<script setup lang="ts">
// Les fichiers abîmés du dossier de données. Le reste s'ouvre sans eux ; ils n'ont pas
// disparu, et le dire évite de croire un projet perdu.
import { onMounted, ref } from "vue";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import type { Unreadable } from "@/lib/types";

const KINDS: Record<Unreadable["kind"], string> = {
  scenes: "Projet", speakers: "Enceinte", cabinets: "Enceinte", bumpers: "Bumper", bumperBars: "Barre de déport", targets: "Target", materials: "Matériau", sounds: "Son",
};
const files = ref<Unreadable[]>([]);
onMounted(async () => {
  try {
    files.value = await api.listUnreadable();
  } catch (e) {
    console.error("fichiers illisibles :", e);
  }
});
</script>

<template>
  <div v-if="files.length > 0" role="alert" class="flex shrink-0 items-start gap-3 border-b border-status-warn/50 bg-card px-4 py-2 text-xs">
    <div class="min-w-0 flex-1">
      <p class="font-semibold">{{ files.length === 1 ? "Un fichier est illisible : il manque dans les listes." : `${files.length} fichiers sont illisibles : ils manquent dans les listes.` }}</p>
      <ul class="mt-1 max-h-24 overflow-y-auto text-muted-foreground">
        <li v-for="f in files" :key="f.path" class="wrap-anywhere select-text" :title="f.reason">{{ KINDS[f.kind] }} : {{ f.path }}</li>
      </ul>
      <p class="mt-1 text-muted-foreground">Rien n'est effacé : remets une sauvegarde à la place, ou retire le fichier.</p>
    </div>
    <Button size="xs" variant="ghost" @click="files = []">Masquer</Button>
  </div>
</template>
