<script setup lang="ts">
// Colonne de droite : les réglages de l'objet choisi, ou ceux du projet quand
// rien n'est choisi.
import { computed } from "vue";
import { LockIcon } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { useProjectContext } from "../context";
import ArrayInspector from "./inspector/ArrayInspector.vue";
import CabinetInspector from "./inspector/CabinetInspector.vue";
import LayersInspector from "./inspector/LayersInspector.vue";
import MicInspector from "./inspector/MicInspector.vue";
import SceneryInspector from "./inspector/SceneryInspector.vue";
import SurfaceInspector from "./inspector/SurfaceInspector.vue";
import AirPanel from "./sound/AirPanel.vue";
import AutofilterPanel from "./sound/AutofilterPanel.vue";
import GainPanel from "./sound/GainPanel.vue";
import GroundPanel from "./sound/GroundPanel.vue";
import TargetPanel from "./sound/TargetPanel.vue";
import WavesPanel from "./sound/WavesPanel.vue";

const { scene, layers, selection, selectedArray, selectedCabinet, selectedSurface, selectedMic, selectedScenery } = useProjectContext().project;
const node = computed(() => (selection.value ? layers.nodes.value.get(selection.value.id) : undefined));
const locked = computed(() => !!selection.value && layers.is("locked", selection.value.id));
/** L'objet, ou les groupes qui le verrouillent. */
const unlock = () => node.value && layers.set([node.value.id, ...node.value.parents], "locked", false);
</script>

<template>
  <aside class="flex w-95 shrink-0 flex-col gap-4 overflow-y-auto border-l border-border bg-card p-4">
    <LayersInspector v-if="layers.picked.value.length > 0 && !selection" />
    <template v-else-if="selection">
      <p v-if="locked" class="flex items-center gap-2 text-xs text-muted-foreground">
        <LockIcon class="size-3.5" /><span class="flex-1">{{ node?.own.locked ? "Verrouillé" : "Verrouillé par son groupe" }} : rien ne se règle.</span>
        <Button size="xs" variant="outline" @click="unlock">Déverrouiller</Button>
      </p>
      <!-- Un bloc désactivé désactive tous ses champs. -->
      <fieldset :disabled="locked" class="flex min-w-0 flex-col gap-4" :class="locked ? 'opacity-60' : ''">
        <ArrayInspector v-if="selectedArray" :key="selection.id" :array="selectedArray" />
        <CabinetInspector v-else-if="selectedCabinet" :key="selection.id" :cabinet="selectedCabinet" />
        <SurfaceInspector v-else-if="selectedSurface" :key="selection.id" :surface="selectedSurface" />
        <MicInspector v-else-if="selectedMic" :key="selection.id" :mic="selectedMic" />
        <SceneryInspector v-else-if="selectedScenery" :key="selection.id" :scenery="selectedScenery" />
      </fieldset>
    </template>
    <template v-else-if="scene">
      <header>
        <h2 class="text-sm font-semibold">Réglages du projet</h2>
        <p class="text-xs text-muted-foreground">Communs à toutes les sources. Choisis un objet pour voir les siens.</p>
      </header>
      <Separator />
      <TargetPanel />
      <Separator />
      <AutofilterPanel />
      <Separator />
      <GainPanel />
      <Separator />
      <GroundPanel />
      <Separator />
      <WavesPanel />
      <Separator />
      <AirPanel />
    </template>
  </aside>
</template>
