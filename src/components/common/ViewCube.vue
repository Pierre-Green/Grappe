<script setup lang="ts">
// Cube d'orientation d'une vue 3D : il tourne avec la caméra. Cliquer une face, une
// arête ou un coin y amène la vue ; le glisser la fait tourner.
import { ref } from "vue";
import { House } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import ActionMenu from "./ActionMenu.vue";
import type { MenuItem } from "@/lib/menu";
import type { Direction } from "@/lib/Viewport";

/** `ownHome` : l'utilisateur a choisi sa vue d'accueil. */
const props = defineProps<{ ownHome: boolean }>();
const emit = defineEmits<{ view: [from: Direction]; home: []; setHome: []; resetHome: []; turn: [dx: number, dy: number] }>();
const homeMenu = (): MenuItem[] => [
  { label: "Prendre la vue actuelle comme accueil", run: () => emit("setHome") },
  { label: "Revenir à la vue d'ensemble", disabled: !props.ownHome, run: () => emit("resetHome") },
];

const SIZE_PX = 60;
const DRAG_TOLERANCE_PX = 4;

// Repère de la salle : x vers le public, y vers la gauche, z en haut.
// `right` et `up` : ce qu'on voit à droite et en haut quand on regarde la face.
const FACES: { label: string; normal: Direction; right: Direction; up: Direction }[] = [
  { label: "Face", normal: [1, 0, 0], right: [0, 1, 0], up: [0, 0, 1] },
  { label: "Arrière", normal: [-1, 0, 0], right: [0, -1, 0], up: [0, 0, 1] },
  { label: "Gauche", normal: [0, 1, 0], right: [-1, 0, 0], up: [0, 0, 1] },
  { label: "Droite", normal: [0, -1, 0], right: [1, 0, 0], up: [0, 0, 1] },
  { label: "Dessus", normal: [0, 0, 1], right: [1, 0, 0], up: [0, 1, 0] },
  { label: "Dessous", normal: [0, 0, -1], right: [1, 0, 0], up: [0, -1, 0] },
];

/** Neuf zones par face : son centre, ses arêtes, ses coins. */
const faces = FACES.map(({ label, normal, right, up }) => ({
  label,
  // L'écran a son y vers le bas, d'où le signe de `up`.
  transform: `matrix3d(${[
    ...right, 0, ...up.map((v) => -v), 0, ...normal, 0, ...normal.map((v) => (v * SIZE_PX) / 2), 1,
  ].join()})`,
  zones: Array.from({ length: 9 }, (_, i) => {
    const [column, row] = [(i % 3) - 1, 1 - Math.floor(i / 3)];
    const from = normal.map((n, k) => n + right[k] * column + up[k] * row) as Direction;
    return { from, key: from.join() };
  }),
}));

const cube = ref<HTMLElement>();
/** La même arête se touche depuis deux faces : elle s'allume sur les deux. */
const hovered = ref<string | null>(null);
const dragging = ref(false);
let last: { x: number; y: number } | null = null;

function onDown(e: PointerEvent) {
  dragging.value = false;
  if (e.button === 0) last = { x: e.clientX, y: e.clientY };
}
function onMove(e: PointerEvent) {
  if (!last || !(e.buttons & 1)) return;
  const [dx, dy] = [e.clientX - last.x, e.clientY - last.y];
  if (!dragging.value) {
    if (Math.hypot(dx, dy) <= DRAG_TOLERANCE_PX) return;
    dragging.value = true;
    hovered.value = null;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  last = { x: e.clientX, y: e.clientY };
  emit("turn", dx, dy);
}
function onClick(from: Direction) {
  // La fin d'un glisser n'est pas un clic.
  if (dragging.value) return;
  // Le cube va tourner sous le pointeur.
  hovered.value = null;
  emit("view", from);
}

/** `rotation` : du repère de la salle à celui de la caméra, par colonnes.
 * Écrit sans passer par Vue : c'est à chaque image. */
function orient(rotation: number[]) {
  const css = rotation.map((v, i) => (i % 3 === 1 ? -v : v).toFixed(5));
  const [x, y, z] = [css.slice(0, 3), css.slice(3, 6), css.slice(6, 9)];
  if (cube.value) cube.value.style.transform = `matrix3d(${[...x, 0, ...y, 0, ...z, 0, 0, 0, 0, 1].join()})`;
}
defineExpose({ orient });
</script>

<template>
  <div class="group size-28 select-none" role="group" aria-label="Orientation de la vue" @contextmenu.stop.prevent>
    <ActionMenu :items="homeMenu">
      <Button
        size="icon-xs" variant="ghost" title="Vue d'accueil (clic droit pour la redéfinir)" aria-label="Vue d'accueil"
        class="absolute top-0 left-0 z-10 text-muted-foreground opacity-60 group-hover:opacity-100 focus-visible:opacity-100"
        @click="emit('home')"
      >
        <House />
      </Button>
    </ActionMenu>
    <div
      class="flex size-full touch-none items-center justify-center perspective-[420px]"
      :class="dragging ? 'cursor-grabbing' : 'cursor-grab'"
      @pointerdown="onDown" @pointermove="onMove" @pointerup="last = null" @pointercancel="last = null"
    >
      <div ref="cube" class="relative transform-3d" :style="{ width: `${SIZE_PX}px`, height: `${SIZE_PX}px` }">
        <div
          v-for="f in faces" :key="f.label" :style="{ transform: f.transform }"
          class="absolute inset-0 grid grid-cols-[1fr_2.6fr_1fr] grid-rows-[1fr_2.6fr_1fr] border border-muted-foreground/50 bg-card backface-hidden"
        >
          <span class="pointer-events-none absolute inset-0 z-10 flex items-center justify-center text-[11px] font-medium text-foreground">
            {{ f.label }}
          </span>
          <div
            v-for="z in f.zones" :key="z.key" class="cursor-pointer"
            :class="hovered === z.key ? 'bg-primary/40' : ''"
            @pointerenter="!dragging && (hovered = z.key)" @pointerleave="hovered = null" @click="onClick(z.from)"
          />
        </div>
      </div>
    </div>
  </div>
</template>
