<script setup lang="ts">
// Les courbes d'un groupe. Celle qu'on règle est en couleur, avec une poignée
// par bande ; les autres restent grises, nommées par leur niveau à gauche.
import { computed, ref } from "vue";
import type { TargetCurve } from "@/lib/types";

const props = defineProps<{ curves: TargetCurve[]; selected: number; readonly: boolean }>();
const emit = defineEmits<{ select: [index: number]; change: [point: number, gainDb: number] }>();

const W = 760;
const H = 340;
const PAD = { left: 74, right: 16, top: 12, bottom: 26 };
const F_MIN = 25;
const F_MAX = 20000;
const TICKS = [31.5, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

const svg = ref<SVGSVGElement>();
const dragging = ref<number | null>(null);
const hovered = ref<number | null>(null);

// Fixe tant que les courbes y tiennent : l'échelle ne bouge pas sous la souris.
const range = computed(() => {
  const all = props.curves.flatMap((c) => c.points.map((p) => p.gainDb));
  return {
    top: Math.max(24, Math.ceil(Math.max(...all) / 6) * 6),
    bottom: Math.min(-18, Math.floor(Math.min(...all) / 6) * 6),
  };
});
const x = (f: number) => PAD.left + (Math.log(f / F_MIN) / Math.log(F_MAX / F_MIN)) * (W - PAD.left - PAD.right);
const y = (db: number) =>
  PAD.top + ((range.value.top - db) / (range.value.top - range.value.bottom)) * (H - PAD.top - PAD.bottom);
const grid = computed(() => {
  const out: number[] = [];
  for (let v = range.value.bottom; v <= range.value.top; v += 6) out.push(v);
  return out;
});
const path = (c: TargetCurve) => c.points.map((p) => `${x(p.frequencyHz)},${y(p.gainDb)}`).join(" ");

/** Étiquettes écartées d'au moins 12 px quand les courbes se touchent. */
const labels = computed(() => {
  const sorted = props.curves
    .map((c, i) => ({ i, text: `${c.levelDba} dB(A)`, y: y(c.points[0].gainDb) }))
    .sort((a, b) => a.y - b.y);
  sorted.forEach((l, k) => {
    if (k > 0) l.y = Math.max(l.y, sorted[k - 1].y + 12);
  });
  return sorted;
});
const current = computed(() => props.curves[props.selected]);
const shown = computed(() => dragging.value ?? hovered.value);

function onMove(e: PointerEvent) {
  if (dragging.value === null || !svg.value) return;
  const box = svg.value.getBoundingClientRect();
  const py = ((e.clientY - box.top) / box.height) * H;
  const { top, bottom } = range.value;
  const db = top - ((py - PAD.top) / (H - PAD.top - PAD.bottom)) * (top - bottom);
  emit("change", dragging.value, Math.round(Math.min(top, Math.max(bottom, db)) * 2) / 2);
}
function onDown(e: PointerEvent, i: number) {
  if (props.readonly) return;
  dragging.value = i;
  svg.value?.setPointerCapture(e.pointerId);
}

const hz = (f: number) => (f < 1000 ? String(f).replace(".", ",") : `${f / 1000}k`);
const signed = (v: number) => `${v > 0 ? "+" : v < 0 ? "−" : ""}${String(Math.abs(v)).replace(".", ",")}`;
</script>

<template>
  <svg
    ref="svg"
    :viewBox="`0 0 ${W} ${H}`"
    class="w-full touch-none select-none"
    role="img"
    aria-label="Courbes target du groupe, une par niveau d'écoute"
    @pointermove="onMove"
    @pointerup="dragging = null"
    @pointercancel="dragging = null"
  >
    <g v-for="v in grid" :key="v">
      <line :x1="PAD.left" :x2="W - PAD.right" :y1="y(v)" :y2="y(v)" class="stroke-border" :stroke-width="v === 0 ? 2 : 1" />
      <text :x="W - PAD.right" :y="y(v) - 3" text-anchor="end" class="fill-muted-foreground" font-size="10">{{ signed(v) }}</text>
    </g>
    <text v-for="f in TICKS" :key="f" :x="x(f)" :y="H - 8" text-anchor="middle" class="fill-muted-foreground" font-size="10">
      {{ hz(f) }}
    </text>
    <template v-for="(c, i) in curves" :key="i">
      <polyline
        v-if="i !== selected"
        :points="path(c)"
        fill="none" class="stroke-muted-foreground/60" stroke-width="1.5" stroke-linejoin="round"
      />
    </template>
    <text
      v-for="l in labels"
      :key="l.i"
      :x="PAD.left - 4"
      :y="l.y + 3"
      text-anchor="end"
      font-size="11"
      class="cursor-pointer"
      :class="l.i === selected ? 'fill-foreground font-semibold' : 'fill-muted-foreground'"
      @click="emit('select', l.i)"
    >
      {{ l.text }}
    </text>
    <template v-if="current">
      <polyline :points="path(current)" fill="none" class="stroke-primary" stroke-width="2" stroke-linejoin="round" />
      <g v-for="(p, i) in current.points" :key="p.frequencyHz">
        <circle :cx="x(p.frequencyHz)" :cy="y(p.gainDb)" :r="shown === i ? 6 : 4.5" class="fill-primary stroke-card" stroke-width="2" />
        <circle
          :cx="x(p.frequencyHz)" :cy="y(p.gainDb)" r="14" fill="transparent"
          :class="readonly ? '' : 'cursor-ns-resize'"
          @pointerdown="onDown($event, i)"
          @pointerenter="hovered = i"
          @pointerleave="hovered = null"
        />
      </g>
      <text
        v-if="shown !== null && current.points[shown]"
        :x="x(current.points[shown].frequencyHz)" :y="y(current.points[shown].gainDb) - 12"
        text-anchor="middle" font-size="11" class="fill-foreground font-semibold"
      >
        {{ signed(current.points[shown].gainDb) }} dB
      </text>
    </template>
  </svg>
</template>
