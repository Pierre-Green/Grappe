<script setup lang="ts">
// Réponse en tiers d'octave au point cliqué, et la target à cette place quand
// l'autofilter a de quoi caler les deux sur la même échelle.
import { computed, ref } from "vue";
import { Button } from "@/components/ui/button";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { decimal, formatDb, shortHz } from "@/lib/format";
import { useProjectContext } from "../context";

const { project, prediction } = useProjectContext();
const { point, mic, response, autofilter } = prediction;

const W = 340;
const H = 150;
const PAD = { left: 30, right: 10, top: 8, bottom: 20 };
const TICKS = [31.5, 63, 125, 250, 500, 1000, 2000, 4000, 8000];

const active = ref<number | null>(null);

const plot = computed(() => {
  const r = response.value;
  if (!r) return null;
  const offset = autofilter.value?.target?.levelOffsetDb;
  const target = offset === undefined ? null : r.targetDb;
  const mean = r.levelsDb.reduce((a, b) => a + b, 0) / r.levelsDb.length;
  // Avec target : dB absolus, système réglé au niveau demandé.
  const values = r.levelsDb.map((v) => (target ? v + offset! : v - mean));
  const all = [...values, ...(target ?? [])];
  const top = target ? Math.ceil(Math.max(...all) / 6) * 6 : Math.max(6, Math.ceil(Math.max(...all) / 6) * 6);
  const bottom = target ? Math.floor(Math.min(...all) / 6) * 6 : Math.min(-6, Math.floor(Math.min(...all) / 6) * 6);
  const [lo, hi] = [Math.log(r.frequenciesHz[0]), Math.log(r.frequenciesHz[r.frequenciesHz.length - 1])];
  const x = (f: number) => PAD.left + ((Math.log(f) - lo) / (hi - lo)) * (W - PAD.left - PAD.right);
  const y = (v: number) => PAD.top + ((top - v) / (top - bottom)) * (H - PAD.top - PAD.bottom);
  // Au plus cinq graduations, quel que soit l'étendue.
  const gap = Math.max(6, Math.ceil((top - bottom) / 5 / 6) * 6);
  const grid: number[] = [];
  for (let v = Math.ceil(bottom / gap) * gap; v <= top; v += gap) grid.push(v);
  const dots = values.map((v, i) => ({ x: x(r.frequenciesHz[i]), y: y(v), hz: r.frequenciesHz[i], v, wanted: target?.[i] ?? null }));
  const wanted = target?.map((v, i) => `${x(r.frequenciesHz[i])},${y(v)}`).join(" ") ?? null;
  return { dots, wanted, grid: grid.map((v) => ({ v, y: y(v) })), ticks: TICKS.filter((f) => f >= r.frequenciesHz[0]).map((f) => ({ f, x: x(f) })) };
});

function onMove(e: PointerEvent) {
  const box = (e.currentTarget as SVGElement).getBoundingClientRect();
  const px = ((e.clientX - box.left) / box.width) * W;
  const dots = plot.value?.dots ?? [];
  active.value = dots.reduce((best, d, i) => (Math.abs(d.x - px) < Math.abs(dots[best].x - px) ? i : best), 0);
}

const reading = computed(() => (active.value === null ? null : plot.value?.dots[active.value]));
</script>

<template>
  <div v-if="point && plot" class="w-[364px] rounded-lg border border-border bg-card/95 p-3 text-xs">
    <div class="mb-1 flex items-center justify-between">
      <span class="flex items-center font-medium">
        <span class="max-w-48 truncate">{{ mic ? mic.name : "Réponse au point" }}</span>
        <InfoTip text="Écart à la moyenne de la courbe, pour une enceinte supposée plate : on lit l'effet de la grappe, de la distance et de l'air, pas sa réponse réelle. Avec une target et l'autofilter : dB par bande, système supposé réglé au niveau voulu, timbre des FIR compris." />
      </span>
      <span class="flex gap-1">
        <Button v-if="!mic" size="xs" variant="ghost" title="Pose un micro à cet endroit" @click="project.addMic(point)">Garder en micro</Button>
        <Button size="xs" variant="ghost" @click="prediction.probe(null)">Fermer</Button>
      </span>
    </div>
    <div class="mb-1 text-muted-foreground tabular-nums">
      <template v-if="reading && reading.wanted !== null">
        {{ shortHz(reading.hz) }}Hz : {{ formatDb(reading.v - reading.wanted) }} / target
      </template>
      <template v-else-if="reading">{{ shortHz(reading.hz) }}Hz : {{ formatDb(reading.v) }}</template>
      <template v-else>x {{ decimal(point[0]) }} · y {{ decimal(point[1]) }} · z {{ decimal(point[2]) }} m</template>
    </div>
    <div v-if="plot.wanted" class="mb-1 flex gap-4 text-muted-foreground">
      <span class="flex items-center gap-1.5"><span class="w-4 border-t-2 border-primary" />Prédit</span>
      <span class="flex items-center gap-1.5">
        <span class="w-4 border-t-2 border-dashed border-muted-foreground" />Target à {{ Math.round(response!.targetLevelDba!) }} dB(A)
      </span>
    </div>
    <svg
      :viewBox="`0 0 ${W} ${H}`"
      class="w-full"
      role="img"
      aria-label="Réponse par tiers d'octave au point choisi"
      @pointermove="onMove"
      @pointerleave="active = null"
    >
      <g v-for="g in plot.grid" :key="g.v">
        <line :x1="PAD.left" :x2="W - PAD.right" :y1="g.y" :y2="g.y" class="stroke-border" stroke-width="1" />
        <text :x="PAD.left - 5" :y="g.y + 3" text-anchor="end" class="fill-muted-foreground" font-size="9">{{ g.v }}</text>
      </g>
      <text v-for="t in plot.ticks" :key="t.f" :x="t.x" :y="H - 6" text-anchor="middle" class="fill-muted-foreground" font-size="9">
        {{ shortHz(t.f) }}
      </text>
      <polyline
        v-if="plot.wanted" :points="plot.wanted"
        fill="none" class="stroke-muted-foreground" stroke-width="2" stroke-dasharray="5 4" stroke-linejoin="round"
      />
      <polyline
        :points="plot.dots.map((d) => `${d.x},${d.y}`).join(' ')"
        fill="none" class="stroke-primary" stroke-width="2" stroke-linejoin="round"
      />
      <template v-if="reading">
        <line :x1="reading.x" :x2="reading.x" :y1="PAD.top" :y2="H - PAD.bottom" class="stroke-muted-foreground" stroke-width="1" />
        <circle :cx="reading.x" :cy="reading.y" r="4" class="fill-primary stroke-card" stroke-width="2" />
      </template>
    </svg>
  </div>
</template>
