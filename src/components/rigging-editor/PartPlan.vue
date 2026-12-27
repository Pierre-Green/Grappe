<script setup lang="ts">
// La pièce de profil, à l'échelle, avec chaque trou numéroté comme dans les listes.
// Cotes en mm dans le repère de la pièce, y vers le haut.
import { computed, ref } from "vue";
import { useElementSize } from "@vueuse/core";
import { decimal } from "@/lib/format";

type Pair = [number, number];
export interface HoleGroup {
  key: string;
  label: string;
  /** Variable de couleur. */
  color: string;
  holes: Pair[];
}
export type Picked = { key: string; index: number } | null;

const props = defineProps<{ outline: Pair[]; groups: HoleGroup[]; centreOfGravity?: Pair | null; label: string }>();
const picked = defineModel<Picked>("picked", { default: null });
const hovered = ref<Picked>(null);

const host = ref<HTMLElement>();
const { width, height } = useElementSize(host);
const MARGIN = 72;

const view = computed(() => {
  const points = [...props.outline, ...props.groups.flatMap((g) => g.holes), [0, 0] as Pair];
  const [xs, ys] = [points.map((p) => p[0]), points.map((p) => p[1])];
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const scale = Math.max(0.01, Math.min((width.value - 2 * MARGIN) / Math.max(1, x1 - x0), (height.value - 2 * MARGIN) / Math.max(1, y1 - y0)));
  const at = ([x, y]: Pair): Pair => [width.value / 2 + (x - (x0 + x1) / 2) * scale, height.value / 2 - (y - (y0 + y1) / 2) * scale];
  return { at, scale };
});
const outlineBox = computed(() => {
  const [xs, ys] = [props.outline.map((p) => p[0]), props.outline.map((p) => p[1])];
  const size = [Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)];
  const [left, top] = view.value.at([Math.min(...xs), Math.max(...ys)]);
  const [right, bottom] = view.value.at([Math.max(...xs), Math.min(...ys)]);
  return { left, top, right, bottom, size };
});
const origin = computed(() => view.value.at([0, 0]));
const same = (a: Picked, key: string, index: number) => a?.key === key && a.index === index;
/** Un numéro sur deux, ou moins, quand les trous sont serrés. */
const every = (g: HoleGroup) => {
  const xs = g.holes.map((h) => h[0] * view.value.scale).sort((a, b) => a - b);
  const gap = Math.min(...xs.slice(1).map((x, i) => x - xs[i]).filter((d) => d > 1));
  return Number.isFinite(gap) ? Math.max(1, Math.ceil(16 / gap)) : 1;
};
const readout = computed(() => {
  const p = hovered.value ?? picked.value;
  const g = props.groups.find((x) => x.key === p?.key);
  const hole = p && g?.holes[p.index];
  if (!p || !g || !hole) return null;
  const [x, y] = view.value.at(hole);
  const text = `${g.label} ${p.index + 1} : ${hole.map((v) => decimal(v, 2).replace("-", "−")).join(" ; ")} mm`;
  return { text, left: Math.min(Math.max(x, 90), width.value - 90), top: y };
});
</script>

<template>
  <div ref="host" class="relative h-full w-full overflow-hidden">
    <svg v-if="width > 0" :width="width" :height="height" role="img" :aria-label="label" class="block select-none" @click.self="picked = null">
      <polygon :points="outline.map((p) => view.at(p).join(',')).join(' ')" class="fill-muted stroke-foreground/60" stroke-width="1.25" stroke-linejoin="round" />
      <!-- Origine du repère. -->
      <g class="stroke-muted-foreground/60" stroke-width="1" stroke-dasharray="4 4">
        <line :x1="origin[0]" :x2="origin[0]" :y1="outlineBox.top - 14" :y2="outlineBox.bottom + 14" />
        <line :x1="outlineBox.left - 14" :x2="outlineBox.right + 14" :y1="origin[1]" :y2="origin[1]" />
      </g>
      <!-- Encombrement. -->
      <g class="fill-muted-foreground stroke-muted-foreground text-xs" stroke-width="1">
        <path :d="`M${outlineBox.left} ${outlineBox.bottom + 26}H${outlineBox.right}m0 -4v8M${outlineBox.left} ${outlineBox.bottom + 22}v8`" fill="none" />
        <path :d="`M${outlineBox.right + 26} ${outlineBox.top}V${outlineBox.bottom}m-4 0h8M${outlineBox.right + 22} ${outlineBox.top}h8`" fill="none" />
        <text :x="(outlineBox.left + outlineBox.right) / 2" :y="outlineBox.bottom + 42" text-anchor="middle" stroke="none">{{ decimal(outlineBox.size[0], 0) }} mm</text>
        <text :x="outlineBox.right + 34" :y="(outlineBox.top + outlineBox.bottom) / 2 + 4" stroke="none">{{ decimal(outlineBox.size[1], 0) }}</text>
      </g>
      <g v-if="centreOfGravity" :transform="`translate(${view.at(centreOfGravity).join(',')})`" class="stroke-foreground" stroke-width="1.5">
        <title>Centre de gravité</title>
        <circle r="6" class="fill-card" /><path d="M-6 0H6M0 -6V6" />
      </g>
      <g v-for="g in groups" :key="g.key">
        <g
          v-for="(h, i) in g.holes" :key="i" class="cursor-pointer" :transform="`translate(${view.at(h).join(',')})`"
          @click="picked = { key: g.key, index: i }" @pointerenter="hovered = { key: g.key, index: i }" @pointerleave="hovered = null"
        >
          <circle r="11" fill="transparent" />
          <circle :r="same(picked, g.key, i) || same(hovered, g.key, i) ? 7 : 5" :style="{ stroke: `var(${g.color})`, fill: same(picked, g.key, i) ? `var(${g.color})` : 'var(--card)' }" stroke-width="2" />
          <text v-if="i % every(g) === 0" y="-11" text-anchor="middle" class="fill-foreground stroke-background text-[11px] [paint-order:stroke]" stroke-width="3" stroke-linejoin="round">{{ i + 1 }}</text>
        </g>
      </g>
    </svg>
    <p
      v-if="readout" class="pointer-events-none absolute -translate-x-1/2 rounded-md border border-border bg-popover px-2 py-1 text-xs whitespace-nowrap text-popover-foreground tabular-nums shadow-sm"
      :style="{ left: `${readout.left}px`, top: `${readout.top + 14}px` }"
    >
      {{ readout.text }}
    </p>
    <ul class="absolute bottom-3 left-3 flex flex-wrap gap-x-4 gap-y-1 text-xs">
      <li v-for="g in groups.filter((x) => x.holes.length > 0)" :key="g.key" class="flex items-center gap-1.5">
        <span class="size-2.5 rounded-full border-2" :style="{ borderColor: `var(${g.color})` }" />{{ g.label }}
      </li>
    </ul>
  </div>
</template>
