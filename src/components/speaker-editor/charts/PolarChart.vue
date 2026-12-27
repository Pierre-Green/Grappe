<script setup lang="ts">
// Les deux coupes à la fréquence choisie, 0° en haut. Niveaux par rapport à l'axe.
import { computed, ref } from "vue";
import { decimal } from "@/lib/format";
import type { DirectivityCut } from "@/lib/types";
import type { Loaded } from "../useAcoustics";
import { deg } from "../labels";

const props = defineProps<{ loaded: Loaded; band: number }>();
const emit = defineEmits<{ position: [index: number] }>();

const FLOOR = -36;
const R = 100;
const NAMES = { horizontal: "Horizontale", vertical: "Verticale" };
const STROKE = { horizontal: "stroke-chart-1", vertical: "stroke-chart-3" };

const level = (index: number) => props.loaded.levels.db[props.band * props.loaded.levels.positions + index];
const place = (angle: number, db: number) => {
  // Au-dessus de l'axe, la courbe peut dépasser le cercle de 0 dB.
  const r = R * Math.max(0, 1 + db / -FLOOR);
  const a = (angle * Math.PI) / 180;
  // Positif à gauche, comme quand on regarde depuis l'enceinte.
  return { x: -Math.sin(a) * r, y: -Math.cos(a) * r };
};
const reference = computed(() => {
  const axis = level(props.loaded.shape.onAxis);
  return Number.isNaN(axis) ? (props.loaded.shape.peakDb[props.band] ?? 0) : axis;
});
const curves = computed(() =>
  props.loaded.shape.cuts.map((cut: DirectivityCut) => {
    const dots = cut.points
      .map((p) => ({ ...p, db: level(p.index) - reference.value }))
      .filter((p) => !Number.isNaN(p.db))
      .map((p) => ({ ...p, ...place(p.angleDeg, p.db) }));
    const closed = dots.length > 0 && dots[0].angleDeg <= -179.9 && dots[dots.length - 1].angleDeg >= 179.9;
    const coverage = cut.coverageDeg[props.band];
    return { plane: cut.plane, dots, coverage, d: dots.map((p, i) => `${i ? "L" : "M"}${p.x},${p.y}`).join("") + (closed ? "Z" : "") };
  }),
);

const active = ref<{ plane: "horizontal" | "vertical"; angleDeg: number; db: number; index: number; x: number; y: number } | null>(null);
function onMove(e: PointerEvent) {
  const svg = e.currentTarget as SVGSVGElement;
  const p = new DOMPoint(e.clientX, e.clientY).matrixTransform(svg.getScreenCTM()!.inverse());
  let nearest = 12;
  active.value = null;
  for (const c of curves.value) {
    for (const dot of c.dots) {
      const d = Math.hypot(dot.x - p.x, dot.y - p.y);
      if (d < nearest) {
        nearest = d;
        active.value = { ...dot, plane: c.plane };
      }
    }
  }
}
</script>

<template>
  <div class="flex min-h-0 gap-3 text-xs">
    <svg
      viewBox="-122 -118 244 236" class="h-full min-h-0 min-w-0 flex-1" role="img" aria-label="Directivité horizontale et verticale"
      @pointermove="onMove" @pointerleave="active = null" @click="active && emit('position', active.index)"
    >
      <circle v-for="db in [0, -6, -12, -18, -24, -30]" :key="db" :r="R * (1 + db / 36)" fill="none" class="stroke-border" :stroke-width="db === 0 ? 1.5 : 0.75" />
      <g v-for="a in [0, 30, 60, 90, 120, 150, 180, -150, -120, -90, -60, -30]" :key="a">
        <line x1="0" y1="0" :x2="place(a, 0).x" :y2="place(a, 0).y" class="stroke-border" stroke-width="0.75" />
        <text :x="place(a, 4).x" :y="place(a, 4).y + 3" text-anchor="middle" font-size="8" class="fill-muted-foreground">{{ Math.abs(a) }}</text>
      </g>
      <text v-for="db in [-6, -18, -30]" :key="db" x="2" :y="-R * (1 + db / 36) - 1" font-size="7" class="fill-muted-foreground">−{{ -db }}</text>
      <path v-for="c in curves" :key="c.plane" :d="c.d" fill="none" stroke-width="2" stroke-linejoin="round" :class="STROKE[c.plane]" />
      <circle v-if="active" :cx="active.x" :cy="active.y" r="3.5" stroke-width="2" class="fill-card" :class="STROKE[active.plane]" />
    </svg>
    <dl class="flex w-36 shrink-0 flex-col gap-3 pt-2 tabular-nums">
      <div v-for="c in curves" :key="c.plane">
        <dt class="flex items-center gap-1.5 text-muted-foreground">
          <svg width="14" height="4"><line x2="14" y1="2" y2="2" stroke-width="2" :class="STROKE[c.plane]" /></svg>{{ NAMES[c.plane] }}
        </dt>
        <dd>{{ c.coverage == null ? "−6 dB non atteints" : `${deg(Math.round(c.coverage))} à −6 dB` }}</dd>
      </div>
      <div v-if="active">
        <dt class="text-muted-foreground">{{ active.plane === "horizontal" ? (active.angleDeg < 0 ? "À droite" : "À gauche") : active.angleDeg < 0 ? "En bas" : "En haut" }}, {{ deg(Math.abs(active.angleDeg)) }}</dt>
        <dd>{{ decimal(active.db).replace("-", "−") }} dB</dd>
      </div>
    </dl>
  </div>
</template>
