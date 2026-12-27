<script setup lang="ts">
// Silhouettes à l'échelle dans un petit cadre. Points en mm, y vers le haut.
import { computed } from "vue";
import type { Vec2 } from "@/lib/types";

export interface Shape {
  points: Vec2[];
  tone?: "box" | "sub" | "bumper";
}
const props = defineProps<{ shapes: Shape[]; label: string }>();

const box = computed(() => {
  const all = props.shapes.flatMap((s) => s.points);
  const xs = all.map((p) => p.x);
  const ys = all.map((p) => -p.y);
  const [x, y] = [Math.min(...xs), Math.min(...ys)];
  const [w, h] = [Math.max(...xs) - x, Math.max(...ys) - y];
  const pad = 0.06 * Math.max(w, h);
  return `${x - pad} ${y - pad} ${w + 2 * pad} ${h + 2 * pad}`;
});
const FILL = { box: "fill-muted", sub: "fill-zone-lift/40", bumper: "fill-zone-orientation/50" };
</script>

<template>
  <svg v-if="shapes.length > 0" :viewBox="box" role="img" :aria-label="label" class="h-full w-full">
    <polygon
      v-for="(s, i) in shapes" :key="i" :points="s.points.map((p) => `${p.x},${-p.y}`).join(' ')"
      class="stroke-foreground/70" :class="FILL[s.tone ?? 'box']" stroke-width="1.2" vector-effect="non-scaling-stroke"
    />
  </svg>
</template>
