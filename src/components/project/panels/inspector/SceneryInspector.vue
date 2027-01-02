<script setup lang="ts">
// Un modèle 3D : son échelle, son sens, sa place, et ce dont il est fait.
import { computed } from "vue";
import NumField from "@/components/common/NumField.vue";
import { Button } from "@/components/ui/button";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { decimal } from "@/lib/format";
import { FILE_UNITS, placeScenery } from "@/lib/scenery";
import type { Scenery } from "@/lib/types";
import { useProjectContext } from "../../context";
import MaterialFields from "./MaterialFields.vue";
import ObjectHeader from "./ObjectHeader.vue";

const props = defineProps<{ scenery: Scenery }>();
const { geometries, failed } = useProjectContext().project.scenery;
const size = computed(() => {
  const geometry = geometries.value.get(props.scenery.file);
  return geometry ? placeScenery(geometry, props.scenery).size : null;
});
const error = computed(() => failed.value.get(props.scenery.file));
/** Un quart de tour autour de la largeur (0) ou de la profondeur (1) du fichier. */
const tip = (axis: 0 | 1) => (props.scenery.tiltDeg[axis] = (props.scenery.tiltDeg[axis] + 90) % 360);
</script>

<template>
  <ObjectHeader v-model="scenery.name" :target="{ kind: 'scenery', id: scenery.id }" />
  <p v-if="error" class="text-xs text-destructive">{{ error }}</p>
  <div class="flex flex-col gap-1">
    <Label class="flex items-center text-xs text-muted-foreground">
      Unité du fichier
      <InfoTip text="Un OBJ ou un STL ne dit pas son unité : elle est devinée d'après sa taille. Si les dimensions ci-dessous sont fausses, change-la." />
    </Label>
    <Select :model-value="String(scenery.unitMm)" @update:model-value="scenery.unitMm = Number($event)">
      <SelectTrigger class="w-full" aria-label="Unité du fichier"><SelectValue /></SelectTrigger>
      <SelectContent><SelectItem v-for="u in FILE_UNITS" :key="u.mm" :value="String(u.mm)">{{ u.label }}</SelectItem></SelectContent>
    </Select>
    <p v-if="size" class="text-xs text-muted-foreground tabular-nums">
      {{ decimal(size[0], 2) }} × {{ decimal(size[1], 2) }} × {{ decimal(size[2], 2) }} m (profondeur × largeur × hauteur)
    </p>
  </div>
  <div class="grid grid-cols-2 gap-2">
    <NumField v-model="scenery.x" label="Avant" unit="m" />
    <NumField v-model="scenery.y" label="Gauche" unit="m" />
    <NumField v-model="scenery.z" label="Altitude du dessous" unit="m" :step="0.1" />
    <NumField v-model="scenery.azimuthDeg" label="Orientation" unit="°" :step="5" />
    <NumField
      :model-value="Math.round(scenery.opacity * 100)" label="Opacité" unit="%" :step="10" :min="5" :max="100"
      @update:model-value="scenery.opacity = $event / 100"
    />
  </div>
  <div class="flex flex-col gap-1.5">
    <span class="text-xs text-muted-foreground">Redresser, par quarts de tour</span>
    <div class="flex gap-1.5">
      <Button size="xs" variant="outline" @click="tip(0)">Basculer vers l'avant</Button>
      <Button size="xs" variant="outline" @click="tip(1)">Basculer de côté</Button>
    </div>
  </div>
  <MaterialFields :object="scenery" />
  <p class="text-xs text-muted-foreground">
    {{ scenery.materialId ? "Ses faces planes de 1 m² et plus renvoient le son. Il n'arrête le son direct que dans le grave, avec le calcul d'ondes." : "Un simple décor : sans matériau, il ne change aucun niveau." }} Verrouille-le pour cliquer à travers dans la vue 3D.
  </p>
</template>
