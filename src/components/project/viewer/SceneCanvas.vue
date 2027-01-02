<script setup lang="ts">
// Pont entre l'état Vue et `SceneViewer` : pousse les données, applique les
// glisser au projet.
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { useStorage } from "@vueuse/core";
import type { Point3 } from "@/lib/types";
import { decimal, formatDb } from "@/lib/format";
import { footingAt } from "@/lib/surfaces";
import type { SavedView, View } from "@/lib/Viewport";
import ActionMenu from "@/components/common/ActionMenu.vue";
import LoadingNotice from "@/components/common/LoadingNotice.vue";
import ViewCube from "@/components/common/ViewCube.vue";
import { useMenus, useProjectContext } from "../context";
import { useSpeakerModels } from "../composables/useSpeakerModels";
import { SceneViewer, type HoverInfo, type MicView, type ViewerTarget } from "./SceneViewer";

const { project, prediction } = useProjectContext();
const { roomMenu } = useMenus();
const { scene, layers } = project;
const { display, result, point, pointSurface, mic, againstTarget, answered } = prediction;

const { models, loading: modelsLoading } = useSpeakerModels(result, project.equipment);

/** Le projet dont tout s'est déjà affiché : le modifier ensuite ne remontre pas le chargement. */
const ready = ref<string | null>(null);
const step = computed(() => {
  const id = scene.value?.id;
  if (!id || ready.value === id) return null;
  if (answered.value !== id) return "Calcul de la prédiction…";
  return modelsLoading.value || project.scenery.loading.value ? "Chargement des modèles 3D…" : null;
});
watch([() => scene.value?.id, step], ([id, now]) => {
  if (id && !now) ready.value = id;
}, { immediate: true });

const host = ref<HTMLElement>();
const cube = ref<InstanceType<typeof ViewCube>>();
/** Rotation de la caméra par pixel de glisser sur le cube, rad. */
const CUBE_TURN = 0.012;
const hover = shallowRef<HoverInfo | null>(null);
let viewer: SceneViewer | null = null;
/** Vues d'accueil choisies, par projet : elles dépendent de la salle. */
const homes = useStorage<Record<string, SavedView>>("vues-accueil", {});
const home = computed(() => homes.value[scene.value?.id ?? ""]);
let framed: string | null = null;
let shown = "";
let base = new Map<string, Point3>();

// Au centimètre, sans traîne binaire dans les champs.
const round = (v: number) => Math.round(v * 100) / 100;

/** Ce que la poignée déplace : tout ce qui est choisi, sauf le verrouillé et le masqué. */
const movable = computed(() => layers.targets.value.filter((t) => !layers.is("locked", t.id) && !layers.is("hidden", t.id)));

const mics = computed<MicView[]>(() =>
  (scene.value?.mics ?? []).map((m) => {
    const at: Point3 = [m.x, m.y, m.z];
    const under = footingAt(scene.value!.surfaces, at);
    return { id: m.id, name: m.name, point: at, floor: under && under.floor <= m.z ? under.floor : 0, active: mic.value?.id === m.id };
  }),
);
/** Un objet 3D se redessine d'ici, sans attendre le calcul, qui n'en lit d'ailleurs pas tous. */
const decor = computed(() => JSON.stringify(scene.value?.scenery ?? []));

/** Position d'un objet ; pour une grappe, z est la hauteur du bumper. */
function positionOf(id: string): Point3 {
  const o = layers.object(id)!;
  if (!("bumperHeight" in o)) return [o.x, o.y, o.z];
  return [o.x, o.y, o.bumperHeight ?? result.value?.arrays.find((v) => v.id === id)?.bumperHeight ?? 0];
}

function onDrag(phase: "start" | "move" | "end", [dx, dy, dz]: Point3) {
  if (phase === "start") {
    base = new Map(movable.value.map((t) => [t.id, positionOf(t.id)]));
    return;
  }
  // Le plus bas arrête tout le monde au sol : les écarts de hauteur restent. Un décor peut
  // descendre plus bas : une fosse, un parking.
  const grounded = [...base].filter(([id]) => layers.nodes.value.get(id)?.kind !== "scenery");
  const down = Math.max(dz, -Math.min(...grounded.map(([, p]) => p[2])));
  for (const [id, from] of base) {
    const target = layers.object(id);
    if (!target) continue;
    target.x = round(from[0] + dx);
    target.y = round(from[1] + dy);
    const z = round(from[2] + down);
    if ("bumperHeight" in target) {
      // Un déplacement horizontal ne doit pas figer la hauteur de la grappe.
      if (dz !== 0 || target.bumperHeight !== null) target.bumperHeight = z;
    } else {
      target.z = z;
    }
  }
}

// Le bouton droit sert aussi à glisser la caméra : le menu s'ouvre au
// relâchement, sur place, et le clic droit du navigateur est ignoré.
let menuFor: [ViewerTarget | null, Point3 | null] = [null, null];
function openMenu(target: ViewerTarget | null, at: Point3 | null, e: PointerEvent) {
  menuFor = [target, at];
  hover.value = null;
  host.value!.dispatchEvent(
    new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: e.clientX, clientY: e.clientY }),
  );
}
function ignoreNative(e: MouseEvent) {
  if (!e.isTrusted) return;
  e.preventDefault();
  e.stopPropagation();
}
const menuItems = () => roomMenu(...menuFor);

function push() {
  if (!viewer) return;
  viewer.update({
    result: result.value,
    models: models.value,
    surfaces: scene.value?.surfaces ?? [],
    mics: mics.value,
    scenery: scene.value?.scenery ?? [],
    sceneryModels: project.scenery.geometries.value,
    selected: layers.targets.value,
    movable: movable.value,
    disabled: layers.muted.value,
    hidden: layers.hidden.value,
    locked: layers.locked.value,
    stepDb: display.stepDb,
    againstTarget: againstTarget.value,
    pointSurface: pointSurface.value,
    axes: display.axes,
    hoists: display.hoists,
    // Un micro se dessine lui-même, sauf masqué.
    point: mic.value && !layers.is("hidden", mic.value.id) ? null : point.value,
  });
  // Cadrer le projet qu'on ouvre, puis ce qu'on y ajoute ; `reframe` ne fait
  // rien une fois que l'utilisateur a bougé la caméra.
  const id = scene.value?.id ?? null;
  if (result.value && id !== framed) {
    framed = id;
    goHome(false);
  }
  const r = result.value;
  const drawn = (scene.value?.scenery ?? []).filter((m) => project.scenery.geometries.value.has(m.file)).map((m) => m.id);
  const now = r ? [...[r.arrays, r.cabinets, r.surfaces, r.excluded, mics.value].flat().map((o) => o.id), ...drawn].sort().join() : shown;
  if (now !== shown) {
    shown = now;
    viewer.reframe();
  }
}

onMounted(() => {
  viewer = new SceneViewer(host.value!, {
    select: (t, add) => {
      // Cliquer la carte lit la réponse à cet endroit, sans quitter ce qu'on
      // règle. Une surface se choisit dans la liste ou au clic droit.
      if (t?.kind === "surface") return;
      if (t) layers.pick(t.id, add ? "toggle" : "only");
      else if (!add) layers.picked.value = [];
    },
    probe: (p, surfaceId) => {
      prediction.probe(p, surfaceId);
    },
    hover: (h) => (hover.value = h),
    drag: onDrag,
    menu: openMenu,
  });
  viewer.onOrient = (rotation) => cube.value?.orient(rotation);
  push();
});
onBeforeUnmount(() => viewer?.destroy());
watch([result, models, mics, decor, project.scenery.geometries, layers.targets, movable, layers.hidden, layers.muted, layers.locked, () => display.stepDb, () => display.axes, () => display.hoists, againstTarget, point], push);

const goTo = (view: View) => viewer?.goTo(view);
function goHome(animated = true) {
  if (home.value) viewer?.restore(home.value, animated);
  else if (animated) goTo("perspective");
  else viewer?.setView("perspective");
}
function setHome() {
  if (viewer && scene.value) homes.value[scene.value.id] = viewer.save();
}
function resetHome() {
  if (scene.value) delete homes.value[scene.value.id];
  goHome();
}
const turn = (dx: number, dy: number) => viewer?.turn(-dx * CUBE_TURN, dy * CUBE_TURN);

const surfaceName = (id: string) => scene.value?.surfaces.find((s) => s.id === id)?.name ?? "Coupe";
</script>

<template>
  <ActionMenu :items="menuItems">
    <div class="relative h-full w-full">
      <div ref="host" class="relative h-full w-full overflow-hidden" @contextmenu.capture="ignoreNative">
        <Teleport to="body">
          <div
            v-if="hover"
            class="pointer-events-none fixed z-50 rounded-md border border-border bg-popover px-2 py-1 text-xs text-popover-foreground shadow-sm"
            :style="{ left: `${hover.clientX + 14}px`, top: `${hover.clientY + 14}px` }"
          >
            <div class="font-semibold tabular-nums">
              {{ hover.relativeDb === null ? "aucun niveau" : `${formatDb(hover.relativeDb)} / ${hover.versusTarget ? "target" : "moyenne public"}` }}
            </div>
            <div class="text-muted-foreground tabular-nums">
              {{ surfaceName(hover.surfaceId) }} · x {{ decimal(hover.point[0]) }} · y
              {{ decimal(hover.point[1]) }} · z {{ decimal(hover.point[2]) }} m
            </div>
          </div>
        </Teleport>
      </div>
      <ViewCube
        ref="cube" class="absolute top-2 right-2"
        :own-home="!!home" @view="goTo" @home="goHome()" @set-home="setHome" @reset-home="resetHome" @turn="turn"
      />
      <div v-if="step" class="pointer-events-none absolute inset-0 flex items-center justify-center">
        <LoadingNotice :label="step" />
      </div>
    </div>
  </ActionMenu>
</template>
