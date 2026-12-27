<script setup lang="ts">
// Lire le relevé choisi, ou le ballon de la prédiction : la courbe d'une position, et la directivité à une fréquence.
import { computed, ref } from "vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import { Checkbox } from "@/components/ui/checkbox";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import FrequencyChart, { type Series } from "../charts/FrequencyChart.vue";
import PolarChart from "../charts/PolarChart.vue";
import { useSpeakerEditor } from "../context";
import { placeText, roundHz } from "../labels";

const { document: doc, acoustics } = useSpeakerEditor();
const { set } = doc;
const { loaded, response, position, mic, band, options } = acoustics;
type Tab = "level" | "phase" | "coverage";
const tab = ref<Tab>("level");
const tabs = computed(() => [
  { value: "level" as Tab, label: "Niveau" },
  ...(set.value?.hasPhase ? [{ value: "phase" as Tab, label: "Phase" }] : []),
  ...(loaded.value?.shape.cuts.length ? [{ value: "coverage" as Tab, label: "Ouverture" }] : []),
]);
const shown = computed({ get: () => (tabs.value.some((t) => t.value === tab.value) ? tab.value : "level"), set: (t) => (tab.value = t) });

const hz = computed(() => loaded.value?.levels.frequenciesHz[band.value] ?? 0);
const bands = computed(() => loaded.value?.levels.frequenciesHz.length ?? 0);
function choose(f: number) {
  const all = loaded.value?.levels.frequenciesHz;
  if (all) band.value = all.reduce((b, x, i) => (Math.abs(Math.log(x / f)) < Math.abs(Math.log(all[b] / f)) ? i : b), 0);
}

const curve = (values: number[] | null | undefined): Series[] => [
  {
    name: "Position choisie", stroke: "stroke-chart-1",
    points: values?.map((value, i) => ({ hz: response.value!.frequenciesHz[i], value })) ?? [],
  },
];
const level = computed(() => {
  const series = curve(response.value?.levelsDb);
  const values = response.value?.levelsDb ?? [0];
  const top = Math.ceil((Math.max(...values) + 1) / 6) * 6;
  // Un creux profond n'écrase pas toute la courbe.
  return { series, range: [Math.max(top - 60, Math.floor(Math.min(...values) / 6) * 6 - 6), top] as [number, number] };
});
const phase = computed(() => curve(response.value?.phasesDeg));
const coverage = computed<Series[]>(() => {
  const now = loaded.value;
  return (now?.shape.cuts ?? []).map((c) => ({
    name: c.plane === "horizontal" ? "Horizontale" : "Verticale",
    stroke: c.plane === "horizontal" ? "stroke-chart-1" : "stroke-chart-3",
    points: c.coverageDeg.map((value, i) => ({ hz: now!.levels.frequenciesHz[i], value })),
  }));
});
</script>

<template>
  <section v-if="loaded" class="flex h-80 shrink-0 flex-col border-t border-border bg-card" aria-label="Acoustique">
    <div class="flex items-center gap-3 border-b border-border px-3 py-2 text-xs">
      <label class="flex min-w-0 flex-1 items-center gap-3">
        <span class="w-16 shrink-0 text-sm font-medium tabular-nums">{{ roundHz(hz) }}</span>
        <input v-model.number="band" type="range" min="0" :max="bands - 1" step="1" class="min-w-0 flex-1 accent-primary" aria-label="Fréquence" />
      </label>
      <Select :model-value="String(options.perOctave)" @update:model-value="options.perOctave = Number($event)">
        <SelectTrigger size="sm" class="w-32" aria-label="Finesse des bandes"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem v-for="n in [3, 6, 12, 24]" :key="n" :value="String(n)">1/{{ n }} octave</SelectItem>
        </SelectContent>
      </Select>
    </div>
    <div class="grid min-h-0 flex-1 grid-cols-[1fr_minmax(18rem,26rem)] gap-3 p-3">
      <div class="flex min-h-0 min-w-0 flex-col gap-1">
        <div class="flex items-center gap-3 text-xs">
          <SegmentedControl v-model="shown" label="Courbe" :options="tabs" />
          <span v-if="shown !== 'coverage' && mic" class="text-muted-foreground tabular-nums">
            {{ placeText(mic) }}
          </span>
          <button v-if="shown !== 'coverage' && position !== loaded.shape.onAxis" class="text-primary hover:underline" @click="position = loaded.shape.onAxis">
            Revenir dans l'axe
          </button>
          <label v-if="shown === 'phase'" class="ml-auto flex items-center gap-1.5">
            <Checkbox v-model="options.removeDelay" />Retirer le temps de trajet
          </label>
        </div>
        <p v-if="shown !== 'coverage' && !response" class="py-6 text-center text-xs text-muted-foreground">Cette position n'a pas été mesurée.</p>
        <FrequencyChart
          v-else-if="shown === 'level'" class="flex-1" label="Niveau à la position choisie" unit="dB"
          :series="level.series" :range="level.range" :gap="level.range[1] - level.range[0] > 36 ? 12 : 6" :marker="hz" @frequency="choose"
        />
        <FrequencyChart
          v-else-if="shown === 'phase'" class="flex-1" label="Phase à la position choisie" unit="°" wraps
          :series="phase" :range="[-180, 180]" :gap="90" :marker="hz" @frequency="choose"
        />
        <FrequencyChart
          v-else class="flex-1" label="Ouverture totale à −6 dB" unit="°"
          :series="coverage" :range="[0, 360]" :gap="90" :marker="hz" @frequency="choose"
        />
      </div>
      <PolarChart v-if="loaded.shape.cuts.length > 0" :loaded="loaded" :band="band" @position="position = $event" />
      <p v-else class="self-center text-center text-xs text-muted-foreground">Pas assez d'angles pour tracer une coupe.</p>
    </div>
  </section>
</template>
