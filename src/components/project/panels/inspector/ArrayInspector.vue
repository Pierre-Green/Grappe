<script setup lang="ts">
// La grappe choisie : ce qu'elle pèse, sa place, ses filtres et son montage.
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import type { PlacedArray } from "@/lib/types";
import { useProjectContext } from "../../context";
import ArrayLoads from "./ArrayLoads.vue";
import ArrayMount from "./ArrayMount.vue";
import ArrayPlacement from "./ArrayPlacement.vue";
import ObjectHeader from "./ObjectHeader.vue";
import SourceFilters from "./SourceFilters.vue";

defineProps<{ array: PlacedArray }>();
const { layout } = useProjectContext();
</script>

<template>
  <ObjectHeader v-model="array.name" :target="{ kind: 'array', id: array.id }" />
  <ArrayLoads :array="array" />
  <SegmentedControl
    v-model="layout.arrayTab"
    label="Réglages de la grappe"
    :options="[{ value: 'place', label: 'Placement' }, { value: 'filters', label: 'Filtres' }, { value: 'mount', label: 'Montage et accroche' }]"
  />
  <ArrayPlacement v-if="layout.arrayTab === 'place'" :array="array" />
  <SourceFilters v-else-if="layout.arrayTab === 'filters'" :source="array" />
  <ArrayMount v-else />
</template>
