<script setup lang="ts">
// La surface choisie : son rôle, ses cotes, ce qu'on y veut.
import { computed } from "vue";
import NumField from "@/components/common/NumField.vue";
import { Checkbox } from "@/components/ui/checkbox";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { Surface } from "@/lib/types";
import { useProjectContext } from "../../context";
import CapStatus from "../sound/CapStatus.vue";
import ObjectHeader from "./ObjectHeader.vue";

const props = defineProps<{ surface: Surface }>();
const { project, prediction } = useProjectContext();
const { scene } = project;

const cap = computed(() => prediction.autofilter.value?.caps.find((c) => c.surfaceId === props.surface.id));

/** Départ de la saisie : ce que la target demande déjà, au dB près. */
function edges(id: string): [number, number] {
  const level = scene.value!.target!.levelDba;
  const wanted = prediction.result.value?.surfaces.find((s) => s.id === id)?.target?.edgesDba;
  const [front, rear] = wanted ?? [level, level];
  return [Math.round(front), Math.round(rear)];
}
</script>

<template>
  <ObjectHeader v-model="surface.name" :target="{ kind: 'surface', id: surface.id }" />
  <div class="flex flex-col gap-2">
    <Label class="flex items-center text-xs text-muted-foreground">
      Rôle
      <InfoTip text="Le public fixe la référence 0 dB. Un mur ou une zone à éviter se lit par rapport à elle." />
    </Label>
    <Select v-model="surface.role">
      <SelectTrigger class="w-full" aria-label="Rôle de la surface"><SelectValue /></SelectTrigger>
      <SelectContent>
        <SelectItem value="audience">Public</SelectItem>
        <SelectItem value="wall">Mur</SelectItem>
        <SelectItem value="avoid">À éviter</SelectItem>
      </SelectContent>
    </Select>
    <div class="grid grid-cols-2 gap-2">
      <NumField v-model="surface.x" label="Avant" unit="m" />
      <NumField v-model="surface.y" label="Gauche" unit="m" />
      <NumField v-model="surface.z" label="Altitude" unit="m" />
      <NumField v-model="surface.earHeight" label="Oreille" unit="m" :step="0.1" :min="0" tip="Hauteur d'écoute au-dessus de la surface. La surface se dessine à son altitude ; ses couleurs donnent le niveau à cette hauteur." />
      <NumField v-model="surface.length" label="Longueur" unit="m" :min="0.1" />
      <NumField v-model="surface.inclineDeg" label="Pente" unit="°" :step="1" :min="-90" :max="90" />
      <NumField v-model="surface.frontWidth" label="Largeur avant" unit="m" :min="0.1" />
      <NumField v-model="surface.rearWidth" label="Largeur arrière" unit="m" :min="0.1" />
      <NumField v-model="surface.azimuthDeg" label="Orientation" unit="°" :step="5" />
    </div>
    <template v-if="scene?.target && surface.role === 'audience'">
      <label class="flex items-center gap-2 text-xs">
        <Checkbox
          :model-value="surface.targetLevelsDba !== null"
          @update:model-value="surface.targetLevelsDba = $event ? edges(surface.id) : null"
        />
        Imposer les niveaux voulus
        <InfoTip text="Sinon, le niveau visé se déduit de la distance aux subs. Imposé, il varie régulièrement de l'avant à l'arrière de la surface." />
      </label>
      <div v-if="surface.targetLevelsDba" class="grid grid-cols-2 gap-2">
        <NumField v-model="surface.targetLevelsDba[0]" label="Devant, dB(A)" :step="1" :min="30" :max="140" />
        <NumField v-model="surface.targetLevelsDba[1]" label="Derrière, dB(A)" :step="1" :min="30" :max="140" />
      </div>
    </template>
    <label class="flex items-center gap-2 text-xs">
      <Checkbox
        :model-value="surface.maxRelativeDb !== null"
        @update:model-value="surface.maxRelativeDb = $event ? 0 : null"
      />
      Jamais plus de…
      <InfoTip text="Niveau à ne dépasser en aucun point de la surface, par rapport à la moyenne du public dans la même bande. L'autofilter le respecte en priorité et signale quand il n'y arrive pas." />
    </label>
    <NumField
      v-if="surface.maxRelativeDb !== null"
      v-model="surface.maxRelativeDb"
      label="Plafond / moyenne du public" unit="dB" :step="1" :min="-40" :max="20"
    />
    <CapStatus v-if="cap" :cap="cap" />
  </div>
</template>
