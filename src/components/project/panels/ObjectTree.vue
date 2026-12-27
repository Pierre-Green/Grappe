<script setup lang="ts">
// Le projet ouvert, puis ses calques.
import { computed } from "vue";
import { SlidersHorizontalIcon } from "@lucide/vue";
import SaveStatus from "@/components/common/SaveStatus.vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { fileName } from "../composables/useProject";
import { useProjectContext } from "../context";
import EquipmentUpdates from "./EquipmentUpdates.vue";
import LayerPanel from "./LayerPanel.vue";

const { project, layout } = useProjectContext();
const { scene, path, status, layers } = project;
const targetName = computed(() => project.catalog.targets.value.find((t) => t.id === scene.value?.target?.groupId)?.name);
</script>

<template>
  <section class="flex max-h-1/2 shrink-0 flex-col gap-2 overflow-y-auto p-3">
    <div class="flex items-center justify-between">
      <h2 class="text-sm font-semibold">Projet</h2>
      <SaveStatus v-if="scene" :status="status" />
    </div>
    <template v-if="scene">
      <p v-if="path" class="truncate text-sm" :title="path">{{ fileName(path) }}</p>
      <template v-else>
        <Input v-model="scene.name" aria-label="Nom du projet" />
        <Button size="xs" variant="outline" class="self-start" @click="project.saveAs">Enregistrer dans un fichier…</Button>
      </template>
      <button
        class="flex items-center gap-2 rounded-md px-1.5 py-1 text-left text-sm hover:bg-accent"
        :class="layers.picked.value.length > 0 ? '' : 'bg-accent text-accent-foreground'"
        :aria-pressed="layers.picked.value.length === 0"
        @click="(layers.picked.value = []), layout.openSettings()"
      >
        <SlidersHorizontalIcon class="size-4 text-muted-foreground" />
        <span class="flex-1">Réglages du projet</span>
        <span class="truncate text-xs text-muted-foreground">{{ targetName }}</span>
      </button>
      <EquipmentUpdates />
    </template>
  </section>
  <LayerPanel />
</template>
