<script setup lang="ts">
// Les pièces dont la bibliothèque a une autre version que le projet. Rien ne change
// sans qu'on le demande ici.
import { computed, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { useProjectContext } from "../context";

const { project } = useProjectContext();
const { differences } = project;
const open = ref(false);
watch(differences, (now) => now.length === 0 && (open.value = false));
const affectsLoads = computed(() => differences.value.some((d) => d.affectsLoads));
</script>

<template>
  <button
    v-if="differences.length > 0" class="rounded-md border border-status-warn/40 bg-status-warn/10 px-2 py-1.5 text-left text-xs hover:bg-status-warn/20"
    @click="open = true"
  >
    {{ differences.length === 1 ? `${differences[0].name} diffère` : `${differences.length} pièces diffèrent` }} de la bibliothèque…
  </button>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-lg">
      <DialogHeader>
        <DialogTitle>Matériel du projet</DialogTitle>
        <DialogDescription>
          Ta bibliothèque a une autre version de ces pièces. Le projet garde la sienne tant que tu ne la remplaces pas.
        </DialogDescription>
      </DialogHeader>
      <ul class="flex max-h-72 flex-col gap-1 overflow-y-auto">
        <li v-for="d in differences" :key="d.id" class="flex items-center justify-between gap-3 rounded-md border border-border px-3 py-2 text-sm">
          <span class="min-w-0">
            <span class="block truncate font-medium">{{ d.name }}</span>
            <span class="text-xs text-muted-foreground">Change : {{ d.parts.join(", ") }}</span>
          </span>
          <Button size="sm" variant="outline" :aria-label="`Mettre à jour ${d.name}`" @click="project.updateEquipment([d.id])">Mettre à jour</Button>
        </li>
      </ul>
      <p v-if="affectsLoads" class="text-xs text-muted-foreground">
        Une fiche d'enceinte ou de bumper sert au calcul des charges : elles seront refaites. Annuler revient en arrière.
      </p>
      <div class="flex justify-end gap-2">
        <Button variant="outline" @click="open = false">Garder ceux du projet</Button>
        <Button @click="project.updateEquipment(differences.map((d) => d.id))">Tout mettre à jour</Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
