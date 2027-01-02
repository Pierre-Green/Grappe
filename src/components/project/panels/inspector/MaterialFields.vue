<script setup lang="ts">
// Ce dont un objet 3D est fait, et s'il est plein ou creux.
import { computed } from "vue";
import NumField from "@/components/common/NumField.vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import WallLoss from "@/components/materials/WallLoss.vue";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { api } from "@/lib/api";
import type { Scenery } from "@/lib/types";
import { useProjectContext } from "../../context";
import MaterialSelect from "../MaterialSelect.vue";

const props = defineProps<{ object: Scenery }>();
const DEFAULT_MM = 100;
const { project } = useProjectContext();
const materials = computed(() => project.catalog.materials.value);
const material = computed(() => materials.value.find((m) => m.id === props.object.materialId));
const usual = (id: string | null) => materials.value.find((m) => m.id === id)?.matter?.thicknessMm ?? DEFAULT_MM;
const chosen = computed<string | null>({
  get: () => props.object.materialId,
  set(id) {
    const { object } = props;
    const before = object.materialId;
    object.materialId = id;
    // Une épaisseur laissée telle que proposée suit le matériau ; une cote saisie reste.
    if (object.wallMm !== null && object.wallMm === usual(before)) object.wallMm = usual(id);
  },
});
const build = computed<"full" | "hollow">({
  get: () => (props.object.wallMm === null ? "full" : "hollow"),
  set: (value) => (props.object.wallMm = value === "full" ? null : usual(props.object.materialId)),
});
</script>

<template>
  <section class="flex flex-col gap-2">
    <div class="flex items-center justify-between">
      <h3 class="flex items-center text-xs text-muted-foreground">
        Matériau
        <InfoTip text="Plein : tout le volume est fait de ce matériau, et l'épaisseur est celle du modèle à chaque endroit. Creux : le modèle n'est qu'une enveloppe, comme un bâtiment ou une tente, et ses parois ont toutes l'épaisseur donnée. Il renvoie alors aussi le son à l'intérieur." />
      </h3>
      <button class="text-xs text-primary hover:underline" @click="api.openLibrary('materials')">Modifier les matériaux</button>
    </div>
    <MaterialSelect v-model="chosen" label="Matériau" none="Aucun (décor)" />
    <template v-if="object.materialId">
      <SegmentedControl v-model="build" label="Plein ou creux" :options="[{ value: 'full', label: 'Plein' }, { value: 'hollow', label: 'Creux' }]" />
      <template v-if="object.wallMm !== null">
        <NumField v-model="object.wallMm" label="Épaisseur des parois" unit="mm" :step="1" :min="0.1" :max="20000" />
        <WallLoss v-if="material?.matter" :matter="material.matter" :thickness-mm="object.wallMm" />
      </template>
    </template>
  </section>
</template>
