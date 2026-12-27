<script setup lang="ts">
// La réponse impulsionnelle d'une prise, et ce qu'en garde la fenêtre.
import { computed, ref } from "vue";
import { useElementSize } from "@vueuse/core";

const props = defineProps<{ points: [number, number][]; windowMs: number }>();
const PAD = { left: 12, right: 12, top: 8, bottom: 20 };
const box = ref<HTMLElement>();
const { width, height } = useElementSize(box);
const W = computed(() => Math.max(200, width.value));
const H = computed(() => Math.max(90, height.value));

/** Arrivée du son : la crête. */
const arrival = computed(() => props.points.reduce((a, b) => (Math.abs(b[1]) > Math.abs(a[1]) ? b : a), [0, 0])[0]);
/** De quoi voir la fenêtre et les premières réflexions qu'elle coupe. */
/** Comme `Window` côté Rust : une fenêtre longue s'ouvre plus tôt. */
const before = computed(() => Math.min(4, Math.max(1, props.windowMs / 10)));
const span = computed(() => [arrival.value - 2 - before.value, arrival.value + Math.max(25, 1.6 * props.windowMs)]);
const x = (ms: number) => PAD.left + ((ms - span.value[0]) / (span.value[1] - span.value[0])) * (W.value - PAD.left - PAD.right);
const y = (v: number) => PAD.top + ((1 - v) / 2) * (H.value - PAD.top - PAD.bottom);
const seen = computed(() => props.points.filter(([t]) => t >= span.value[0] && t <= span.value[1]));
const path = computed(() => seen.value.map(([t, v], i) => `${i ? "L" : "M"}${x(t).toFixed(1)},${y(v).toFixed(1)}`).join(""));
const ticks = computed(() => {
  const gap = [5, 10, 20, 50].find((g) => (span.value[1] - span.value[0]) / g <= 10) ?? 50;
  const out: number[] = [];
  for (let t = Math.ceil(span.value[0] / gap) * gap; t <= span.value[1]; t += gap) out.push(t);
  return out;
});
</script>

<template>
  <div ref="box" class="min-h-0 overflow-hidden">
    <svg :width="W" :height="H" role="img" aria-label="Réponse impulsionnelle">
      <rect :x="x(arrival - before)" :y="PAD.top" :width="x(arrival + windowMs) - x(arrival - before)" :height="H - PAD.top - PAD.bottom" class="fill-primary/10" />
      <line :x1="PAD.left" :x2="W - PAD.right" :y1="y(0)" :y2="y(0)" class="stroke-border" />
      <text v-for="t in ticks" :key="t" :x="x(t)" :y="H - 6" text-anchor="middle" font-size="10" class="fill-muted-foreground">{{ t }} ms</text>
      <path :d="path" fill="none" class="stroke-chart-1" stroke-width="1.5" stroke-linejoin="round" />
    </svg>
  </div>
</template>
