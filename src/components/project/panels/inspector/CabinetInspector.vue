<script setup lang="ts">
// Une enceinte posée seule, ou un montage de subs : sa place, son niveau, son calage et
// ses filtres. L'autofilter ne règle pas les subs : ils n'ont pas d'onglet.
import { computed } from "vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import NumField from "@/components/common/NumField.vue";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { PlacedCabinet } from "@/lib/types";
import { useSourceCatalog } from "@/composables/useSourceCatalog";
import { useProjectContext } from "../../context";
import ObjectHeader from "./ObjectHeader.vue";
import MatrixFields from "./MatrixFields.vue";
import PolarityField from "./PolarityField.vue";
import ProposedGain from "./ProposedGain.vue";
import SourceFilters from "./SourceFilters.vue";
import SubSetupFields from "./SubSetupFields.vue";

const props = defineProps<{ cabinet: PlacedCabinet }>();
const { singleGroups, single } = useSourceCatalog();
const { layout, prediction } = useProjectContext();
const { result } = prediction;
const model = computed(() => single(props.cabinet.modelId));
const filtered = computed(() => !!model.value && model.value.kind !== "subwoofer");
/** L'onglet est commun avec les grappes : « Montage » n'existe pas ici. */
const tab = computed({
  get: () => (filtered.value && layout.arrayTab === "filters" ? "filters" : "place"),
  set: (t) => (layout.arrayTab = t),
});
const view = computed(() => result.value?.cabinets.find((c) => c.id === props.cabinet.id));
</script>

<template>
  <ObjectHeader v-model="cabinet.name" :target="{ kind: 'cabinet', id: cabinet.id }" />
  <SegmentedControl
    v-if="filtered" v-model="tab" label="Réglages de l'enceinte"
    :options="[{ value: 'place', label: 'Placement' }, { value: 'filters', label: 'Filtres' }]"
  />
  <SourceFilters v-if="tab === 'filters'" :source="cabinet" />
  <template v-else>
    <div class="flex flex-col gap-1">
      <Label class="text-xs text-muted-foreground">Modèle</Label>
      <Select v-model="cabinet.modelId">
        <SelectTrigger class="w-full" aria-label="Modèle"><SelectValue placeholder="Modèle supprimé" /></SelectTrigger>
        <SelectContent>
          <SelectGroup v-for="g in singleGroups.filter((x) => x.sources.length > 0)" :key="g.kind">
            <SelectLabel>{{ g.plural }}</SelectLabel>
            <SelectItem v-for="s in g.sources" :key="s.id" :value="s.id">{{ s.name }}</SelectItem>
          </SelectGroup>
        </SelectContent>
      </Select>
    </div>
    <div class="grid grid-cols-2 gap-2">
      <NumField v-model="cabinet.x" label="Avant" unit="m" />
      <NumField v-model="cabinet.y" label="Gauche" unit="m" />
      <NumField v-model="cabinet.z" label="Altitude du dessous" unit="m" :step="0.1" :min="0" />
      <NumField v-model="cabinet.azimuthDeg" label="Orientation" unit="°" :step="5" />
      <NumField v-if="!cabinet.setup" v-model="cabinet.tiltDeg" label="Inclinaison vers le bas" unit="°" :step="1" :min="-90" :max="90" />
      <NumField v-model="cabinet.gainDb" label="Gain" unit="dB" />
      <NumField v-model="cabinet.delayMs" label="Retard" unit="ms" :step="0.1" :min="0" />
    </div>
    <SubSetupFields v-if="cabinet.setup || model?.kind === 'subwoofer'" v-model="cabinet.setup" :view="view" :width-m="(model?.width ?? 1000) / 1000" />
    <ProposedGain :id="cabinet.id" />
    <MatrixFields v-model="cabinet.matrix" />
    <PolarityField v-model="cabinet.inverted" />
  </template>
</template>
