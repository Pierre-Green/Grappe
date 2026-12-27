<script setup lang="ts">
// Où est la grappe, et laquelle c'est.
import { computed } from "vue";
import NumField from "@/components/common/NumField.vue";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { PlacedArray } from "@/lib/types";
import { useProjectContext } from "../../context";
import MatrixFields from "./MatrixFields.vue";
import PolarityField from "./PolarityField.vue";
import ProposedGain from "./ProposedGain.vue";

const props = defineProps<{ array: PlacedArray }>();
const { project, prediction } = useProjectContext();
const { scene } = project;

const height = computed(
  () =>
    props.array.bumperHeight ??
    prediction.result.value?.arrays.find((a) => a.id === props.array.id)?.bumperHeight ??
    0,
);
</script>

<template>
  <div class="flex flex-col gap-3">
    <div class="flex flex-col gap-1">
      <Label class="text-xs text-muted-foreground">Montage utilisé</Label>
      <Select v-model="array.clusterId">
        <SelectTrigger class="w-full" aria-label="Montage utilisé"><SelectValue placeholder="Grappe supprimée" /></SelectTrigger>
        <SelectContent>
          <SelectItem v-for="c in scene?.clusters" :key="c.id" :value="c.id">{{ c.name }}</SelectItem>
        </SelectContent>
      </Select>
    </div>
    <div class="grid grid-cols-2 gap-2">
      <NumField v-model="array.x" label="Avant" unit="m" />
      <NumField v-model="array.y" label="Gauche" unit="m" />
      <NumField :model-value="height" label="Hauteur du bumper" unit="m" :min="0" @update:model-value="array.bumperHeight = $event" />
      <NumField v-model="array.azimuthDeg" label="Orientation" unit="°" :step="1" />
      <NumField v-model="array.gainDb" label="Gain" unit="dB" />
      <NumField v-model="array.delayMs" label="Retard" unit="ms" :step="0.1" :min="0" />
    </div>
    <ProposedGain :id="array.id" />
    <MatrixFields v-model="array.matrix" />
    <PolarityField v-model="array.inverted" />
    <Button v-if="array.bumperHeight !== null" size="xs" variant="ghost" class="self-start" @click="array.bumperHeight = null">
      Reprendre la hauteur enregistrée dans le montage
    </Button>
  </div>
</template>
