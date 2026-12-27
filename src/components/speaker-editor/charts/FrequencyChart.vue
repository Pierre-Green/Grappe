<script setup lang="ts">
// Une grandeur selon la fréquence : niveau, phase ou ouverture. Une seule échelle.
import { computed, ref } from "vue";
import { useElementSize } from "@vueuse/core";
import { decimal, shortHz } from "@/lib/format";
import { roundHz } from "../labels";

export interface Series {
  name: string;
  /** Classes de la courbe et de sa pastille. */
  stroke: string;
  points: { hz: number; value: number | null }[];
}
const props = defineProps<{
  label: string;
  unit: string;
  series: Series[];
  range: [number, number];
  gap: number;
  /** Coupe le trait aux retours de phase. */
  wraps?: boolean;
  /** Fréquence choisie, soulignée. */
  marker?: number;
}>();
const emit = defineEmits<{ frequency: [hz: number] }>();

const PAD = { left: 40, right: 12, top: 8, bottom: 20 };
const TICKS = [20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000];
const box = ref<HTMLElement>();
const { width, height } = useElementSize(box);
const W = computed(() => Math.max(200, width.value));
const H = computed(() => Math.max(90, height.value));

const span = computed<[number, number]>(() => {
  const hz = props.series.flatMap((s) => s.points.map((p) => p.hz));
  return hz.length > 1 ? [Math.min(...hz), Math.max(...hz)] : [20, 20000];
});
const x = (f: number) =>
  PAD.left + (Math.log(f / span.value[0]) / Math.log(span.value[1] / span.value[0])) * (W.value - PAD.left - PAD.right);
const y = (v: number) =>
  PAD.top + ((props.range[1] - v) / (props.range[1] - props.range[0])) * (H.value - PAD.top - PAD.bottom);
const grid = computed(() => {
  const out: number[] = [];
  for (let v = Math.ceil(props.range[0] / props.gap) * props.gap; v <= props.range[1]; v += props.gap) out.push(v);
  return out;
});
const ticks = computed(() => TICKS.filter((f) => f >= span.value[0] && f <= span.value[1]));

const paths = computed(() =>
  props.series.map((s) => {
    let d = "";
    let last: number | null = null;
    for (const { hz, value } of s.points) {
      const cut = value === null || last === null || (props.wraps && Math.abs(value - last) > 180);
      if (value !== null) d += `${cut ? "M" : "L"}${x(hz).toFixed(1)},${y(value).toFixed(1)}`;
      last = value;
    }
    return { ...s, d };
  }),
);

const active = ref<number | null>(null);
const at = (e: PointerEvent | MouseEvent) => {
  const px = e.clientX - (e.currentTarget as SVGElement).getBoundingClientRect().left;
  const t = Math.min(1, Math.max(0, (px - PAD.left) / (W.value - PAD.left - PAD.right)));
  return span.value[0] * (span.value[1] / span.value[0]) ** t;
};
const reading = computed(() => {
  const f = active.value;
  if (f === null) return null;
  const near = (a: Series["points"][number], b: Series["points"][number]) => (Math.abs(Math.log(b.hz / f)) < Math.abs(Math.log(a.hz / f)) ? b : a);
  const read = props.series.filter((s) => s.points.length > 0).map((s) => ({ ...s, point: s.points.reduce(near) }));
  return read.length > 0 ? { hz: read[0].point.hz, read } : null;
});
const text = (v: number | null) => (v === null ? "–" : `${decimal(v).replace("-", "−")} ${props.unit}`);
</script>

<template>
  <div class="flex min-h-0 flex-col text-xs">
    <div class="flex h-5 items-center gap-4 text-muted-foreground tabular-nums">
      <template v-if="series.length > 1 || reading">
        <span v-if="reading" class="text-foreground">{{ roundHz(reading.hz) }}</span>
        <span v-for="(s, i) in series" :key="s.name" class="flex items-center gap-1.5">
          <svg v-if="series.length > 1" width="14" height="4"><line x2="14" y1="2" y2="2" stroke-width="2" :class="s.stroke" /></svg>
          <template v-if="series.length > 1">{{ s.name }}</template>
          <span v-if="reading?.read[i]" class="text-foreground">{{ text(reading.read[i].point.value) }}</span>
        </span>
      </template>
    </div>
    <div ref="box" class="min-h-0 flex-1 overflow-hidden">
      <svg
        :width="W" :height="H" role="img" :aria-label="label"
        @pointermove="active = at($event)" @pointerleave="active = null" @click="emit('frequency', at($event))"
      >
        <g v-for="v in grid" :key="v">
          <line :x1="PAD.left" :x2="W - PAD.right" :y1="y(v)" :y2="y(v)" class="stroke-border" />
          <text :x="PAD.left - 6" :y="y(v) + 3" text-anchor="end" font-size="10" class="fill-muted-foreground">{{ String(v).replace("-", "−") }}</text>
        </g>
        <text v-for="f in ticks" :key="f" :x="x(f)" :y="H - 6" text-anchor="middle" font-size="10" class="fill-muted-foreground">{{ shortHz(f) }}</text>
        <line
          v-if="marker && marker >= span[0] && marker <= span[1]" :x1="x(marker)" :x2="x(marker)" :y1="PAD.top" :y2="H - PAD.bottom"
          class="stroke-muted-foreground" stroke-dasharray="3 3"
        />
        <path v-for="p in paths" :key="p.name" :d="p.d" fill="none" :class="p.stroke" stroke-width="2" stroke-linejoin="round" />
        <template v-if="reading">
          <line :x1="x(reading.hz)" :x2="x(reading.hz)" :y1="PAD.top" :y2="H - PAD.bottom" class="stroke-muted-foreground" />
          <template v-for="s in reading.read" :key="s.name">
            <circle v-if="s.point.value !== null" :cx="x(s.point.hz)" :cy="y(s.point.value)" r="4" class="fill-card" :class="s.stroke" stroke-width="2" />
          </template>
        </template>
      </svg>
    </div>
  </div>
</template>
