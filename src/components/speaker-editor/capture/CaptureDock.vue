<script setup lang="ts">
// Juger la prise choisie : courbe, réponse impulsionnelle, et ce qui cloche.
import { computed, ref } from "vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import { decimal } from "@/lib/format";
import FrequencyChart, { type Series } from "../charts/FrequencyChart.vue";
import ImpulseChart from "../charts/ImpulseChart.vue";
import PolarChart from "../charts/PolarChart.vue";
import { useSpeakerEditor } from "../context";
import { placeText, roundHz } from "../labels";

const { capture } = useSpeakerEditor();
const { take, live, point, band, frequency, settings, selected, running, points } = capture;
type Tab = "level" | "phase" | "impulse";
const tab = ref<Tab>("level");
const tabs = computed(() => [
  { value: "level" as Tab, label: "Niveau" },
  ...(take.value?.response.phasesDeg ? [{ value: "phase" as Tab, label: "Phase" }] : []),
  { value: "impulse" as Tab, label: "Impulsion" },
]);
const shown = computed({ get: () => (tabs.value.some((t) => t.value === tab.value) ? tab.value : "level"), set: (t) => (tab.value = t) });
const curve = (values: number[] | null | undefined): Series[] => [
  { name: "Position choisie", stroke: "stroke-chart-1", points: values?.map((value, i) => ({ hz: take.value!.response.frequenciesHz[i], value })) ?? [] },
];
const level = computed(() => {
  const values = take.value?.response.levelsDb ?? [0];
  const top = Math.ceil((Math.max(...values) + 1) / 6) * 6;
  return { series: curve(values), range: [Math.max(top - 60, Math.floor(Math.min(...values) / 6) * 6 - 6), top] as [number, number] };
});
const hz = computed(() => live.value?.levels.frequenciesHz[band.value] ?? 0);
const bands = computed(() => live.value?.levels.frequenciesHz.length ?? 0);

/** Ce qui rend une prise douteuse, le plus grave d'abord. */
const warnings = computed(() => {
  const q = take.value?.quality;
  if (!q || !point.value) return [];
  const out: string[] = [];
  if (q.recordedDbfs > -0.5) out.push("L'entrée sature : baisse le gain du micro.");
  if (q.dynamicDb < 30) out.push("Le son dépasse à peine du bruit : monte le niveau ou rallonge le sweep.");
  const expected = point.value.mic.distanceM;
  // Au-delà de 90°, un reflet peut être plus fort que le son direct.
  const facing = Math.abs(point.value.mic.horizontalDeg) <= 90;
  if (q.heardAtM !== null && facing && Math.abs(q.heardAtM - expected) > 0.15) {
    out.push(`Le son arrive à ${decimal(q.heardAtM, 2)} m, pas à ${decimal(expected, 2)} m : vérifie la distance.`);
  }
  return out;
});
</script>

<template>
  <section v-if="take" class="flex h-80 shrink-0 flex-col border-t border-border bg-card" aria-label="Prise de mesure">
    <div class="flex items-center gap-3 border-b border-border px-3 py-2 text-xs">
      <SegmentedControl v-model="shown" label="Courbe" :options="tabs" />
      <span v-if="point" class="text-muted-foreground tabular-nums">Position {{ selected + 1 }} : {{ placeText(point.mic) }}</span>
      <label class="ml-auto flex items-center gap-2 tabular-nums" title="Coupe les réflexions qui arrivent après. Plus court, on perd le grave.">
        Fenêtre
        <input
          type="range" min="2" max="140" step="1" class="w-32 accent-primary" aria-label="Fenêtre, en millisecondes" :disabled="running"
          :value="settings.windowMs" @change="capture.setWindow(Number(($event.target as HTMLInputElement).value))"
        />
        <span class="w-36">{{ settings.windowMs }} ms, dès {{ roundHz(1000 / settings.windowMs) }}</span>
      </label>
    </div>
    <div class="grid min-h-0 flex-1 gap-3 p-3" :class="live?.shape.cuts.length ? 'grid-cols-[1fr_minmax(18rem,26rem)]' : ''">
      <div class="flex min-h-0 min-w-0 flex-col gap-1">
        <p v-if="warnings.length > 0" role="status" class="text-xs text-status-warn">{{ warnings.join(" ") }}</p>
        <p v-else class="text-xs text-muted-foreground tabular-nums">
          Son {{ decimal(take.quality.dynamicDb, 0) }} dB au-dessus du bruit · crête du micro {{ decimal(take.quality.recordedDbfs, 0).replace("-", "−") }} dBFS{{
            take.quality.heardAtM === null ? " · sans retour de référence, pas de phase" : ` · son arrivé à ${decimal(take.quality.heardAtM, 2)} m`
          }}
        </p>
        <FrequencyChart
          v-if="shown === 'level'" class="flex-1" label="Niveau à la position choisie" unit="dB" :series="level.series" :range="level.range"
          :gap="level.range[1] - level.range[0] > 36 ? 12 : 6" :marker="hz" @frequency="frequency = $event"
        />
        <FrequencyChart
          v-else-if="shown === 'phase'" class="flex-1" label="Phase, temps de trajet retiré" unit="°" wraps
          :series="curve(take.response.phasesDeg)" :range="[-180, 180]" :gap="90" :marker="hz" @frequency="frequency = $event"
        />
        <ImpulseChart v-else class="flex-1" :points="take.impulse" :window-ms="settings.windowMs" />
      </div>
      <div v-if="live?.shape.cuts.length" class="flex min-h-0 flex-col gap-1">
        <label class="flex items-center gap-2 text-xs">
          <span class="w-14 shrink-0 font-medium tabular-nums">{{ roundHz(hz) }}</span>
          <input v-model.number="band" type="range" min="0" :max="bands - 1" step="1" class="min-w-0 flex-1 accent-primary" aria-label="Fréquence" />
        </label>
        <PolarChart class="flex-1" :loaded="live" :band="band" @position="points[$event] && (selected = $event)" />
      </div>
    </div>
  </section>
</template>
