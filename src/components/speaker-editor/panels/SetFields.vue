<script setup lang="ts">
// Ce qu'on doit savoir d'un relevé, à l'import comme après.
import { computed, useId } from "vue";
import NumField from "@/components/common/NumField.vue";
import { Input } from "@/components/ui/input";
import { Checkbox } from "@/components/ui/checkbox";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { MeasurementLevel, Symmetry } from "@/lib/types";
import { useSpeakerEditor } from "../context";
import { isLow, originName, roundHz, SYMMETRIES, wayNames, wholeBand } from "../labels";

interface Fields {
  name: string;
  way: string;
  originId: string;
  symmetry: Symmetry;
  level: MeasurementLevel;
  predictionHz: [number, number] | null;
  farField: boolean;
}
const props = defineProps<{ bandHz: [number, number]; /** L'origine est déjà choisie ailleurs. */ fixedOrigin?: boolean; /** Aucune position hors de l'axe : rien ne dit la forme. */ axisOnly?: boolean }>();
const set = defineModel<Fields>({ required: true });
/** Le ballon reprend-il la réponse dans l'axe ? */
const axis = defineModel<boolean>("axis", { required: true });
const { data, crossoverHz } = useSpeakerEditor().document;
/** Le grave d'une enceinte à guide : le ballon en prend le niveau et la phase. */
const low = computed(() => crossoverHz.value !== null && isLow(set.value.way));
const id = useId();
function setEdge(i: 0 | 1, hz: number) {
  const next: [number, number] = [...set.value.predictionHz!];
  next[i] = hz;
  // Rust refuse une bande à l'envers, et avec elle tout le dossier.
  if (next[0] < next[1]) set.value.predictionHz = next;
}
const setKind = (kind: unknown) => (set.value.level = kind === "spl" ? { kind: "spl", inputVolts: 2.83 } : { kind: "relative" });
</script>

<template>
  <div class="flex min-w-0 flex-col gap-3">
    <div class="flex flex-col gap-1">
      <Label :for="`${id}-name`" class="text-xs text-muted-foreground">Nom</Label>
      <Input :id="`${id}-name`" v-model="set.name" />
    </div>
    <div class="flex flex-col gap-1">
      <Label class="text-xs text-muted-foreground">Voie mesurée</Label>
      <Select v-model="set.way">
        <SelectTrigger class="w-full" aria-label="Voie mesurée"><SelectValue placeholder="Sans voie" /></SelectTrigger>
        <SelectContent><SelectItem v-for="w in wayNames(data?.measurements ?? [])" :key="w" :value="w">{{ w }}</SelectItem></SelectContent>
      </Select>
      <p v-if="low" class="text-xs text-muted-foreground">
        Tous les haut-parleurs de grave ensemble, sans le guide. Le ballon en prend le niveau et la phase, et fait le raccord à
        {{ roundHz(crossoverHz!) }}. Mesure d'aussi loin que possible.
        <template v-if="bandHz[0] > crossoverHz! / 4">Ce relevé ne descend qu'à {{ roundHz(bandHz[0]) }} : une fenêtre plus longue irait plus bas.</template>
      </p>
    </div>
    <div v-if="!fixedOrigin" class="flex flex-col gap-1">
      <Label class="text-xs text-muted-foreground">Mesuré depuis</Label>
      <Select v-model="set.originId">
        <SelectTrigger class="w-full" aria-label="Origine"><SelectValue>{{ originName(data?.origins ?? [], set.originId) }}</SelectValue></SelectTrigger>
        <SelectContent><SelectItem v-for="o in data?.origins" :key="o.id" :value="o.id">{{ o.name }}</SelectItem></SelectContent>
      </Select>
    </div>
    <div class="flex flex-col gap-1">
      <Label class="flex items-center text-xs text-muted-foreground">
        Symétrie de l'enceinte
        <InfoTip text="Ce qu'on a le droit de recopier là où rien n'a été mesuré. Sans symétrie, seules les positions mesurées sont montrées : il faut alors faire le tour complet." />
      </Label>
      <Select v-model="set.symmetry">
        <SelectTrigger class="w-full" aria-label="Symétrie"><SelectValue /></SelectTrigger>
        <SelectContent><SelectItem v-for="s in SYMMETRIES" :key="s.value" :value="s.value">{{ s.label }}</SelectItem></SelectContent>
      </Select>
    </div>
    <div class="grid grid-cols-2 items-end gap-2">
      <div class="flex min-w-0 flex-col gap-1">
        <Label class="text-xs text-muted-foreground">Niveaux</Label>
        <Select :model-value="set.level.kind" @update:model-value="setKind">
          <SelectTrigger class="w-full" aria-label="Type de niveau"><SelectValue /></SelectTrigger>
          <SelectContent><SelectItem value="spl">dB SPL</SelectItem><SelectItem value="relative">Relatifs</SelectItem></SelectContent>
        </Select>
      </div>
      <NumField v-if="set.level.kind === 'spl'" v-model="set.level.inputVolts" label="Tension d'entrée" unit="V" :step="0.01" :min="0.001" :max="1000" />
    </div>
    <div class="flex flex-col gap-2 border-t pt-3">
      <Label v-if="!axisOnly || set.predictionHz" class="flex items-center gap-2 text-xs">
        <Checkbox :model-value="!!set.predictionHz" @update:model-value="set.predictionHz = $event ? wholeBand(bandHz) : null" />
        Donner sa forme au ballon
        <InfoTip text="Le relevé corrige la fiche dans les directions mesurées ; celui du grave la remplace. Si deux relevés se recouvrent, celui qui fait le tour l'emporte, puis le premier de la liste." />
      </Label>
      <div v-if="set.predictionHz" class="grid grid-cols-2 gap-2">
        <NumField :model-value="set.predictionHz[0]" label="De" unit="Hz" :step="10" :min="1" :max="100000" @update:model-value="setEdge(0, $event)" />
        <NumField :model-value="set.predictionHz[1]" label="À" unit="Hz" :step="100" :min="1" :max="100000" @update:model-value="setEdge(1, $event)" />
      </div>
      <Label v-if="!low" class="flex items-center gap-2 text-xs">
        <Checkbox :model-value="axis" @update:model-value="axis = $event === true" />
        Donner sa réponse dans l'axe
        <InfoTip text="Le ballon reprend les creux et les bosses mesurés dans l'axe, ramenés à 0 dB en moyenne, au lieu de les supposer plats. À laisser vide si l'enceinte est corrigée à plat par un processeur. Un seul relevé à la fois." />
      </Label>
      <Label class="flex items-center gap-2 text-xs">
        <Checkbox :model-value="set.farField" @update:model-value="set.farField = $event === true" />
        Polaires en champ lointain
        <InfoTip text="À cocher pour une simulation qui donne des polaires à l'infini. À laisser vide pour une vraie mesure : la distance du micro est alors prise en compte." />
      </Label>
    </div>
  </div>
</template>
