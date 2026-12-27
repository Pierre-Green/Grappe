<script setup lang="ts">
// Montage d'exemple : les perçages seuls. Une flèche d'effort y serait une valeur
// inventée. Mêmes positions globales que les autres couches, venues de Rust.

import { computed } from "vue";
import type { Vec2 } from "@/lib/types";
import { useViewer } from "../context";
import { toLocal } from "../geometry";
import { useShapes } from "../composables/useShapes";

const { result, colors } = useViewer();
const { hole } = useShapes();

const globalHoles = computed(() => {
  const bv = result.value.bumperView;
  const muted = colors.value.mutedForeground;
  const r = bv.rigging;
  const pts: { p: Vec2; r: number }[] = [
    ...(r?.bumperHolesGlobal ?? []).map((p) => ({ p, r: 2.5 })),
    ...(r?.bumperLinkHolesGlobal ?? []).map((p) => ({ p, r: 2.5 })),
    ...(r?.barPinsGlobal ?? []).map((p) => ({ p, r: 3 })),
    ...(r?.barHolesGlobal ?? []).map((p) => ({ p, r: 2 })),
    ...[bv.pivotPointGlobal, bv.orientationPointGlobal, bv.pairAnchorHoleGlobal, bv.pairLatchHoleGlobal]
      .filter((p): p is Vec2 => p !== null)
      .map((p) => ({ p, r: 3 })),
  ];
  return pts.map(({ p, r }) => ({ ...hole(p, muted, r), listening: false }));
});

const barOutline = computed(() => {
  const outline = result.value.bumperView.rigging?.barOutlineGlobal ?? [];
  if (outline.length === 0) return null;
  const muted = colors.value.mutedForeground;
  return {
    points: outline.map(toLocal).flatMap((p) => [p.x, p.y]),
    closed: true,
    fill: muted,
    opacity: 0.25,
    stroke: muted,
    listening: false,
  };
});
</script>

<template>
  <v-line v-if="barOutline" :config="barOutline" />
  <v-circle v-for="(h, i) in globalHoles" :key="'g-' + i" :config="h" />
</template>
