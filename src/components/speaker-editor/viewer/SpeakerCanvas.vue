<script setup lang="ts">
// Pont entre l'état Vue et `SpeakerViewer`.
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { api } from "@/lib/api";
import type { Point3 } from "@/lib/types";
import type { ViewPreset } from "@/lib/Viewport";
import { useSpeakerEditor } from "../context";
import { tabOf } from "../useSpeakerDocument";
import { loadMesh, type MeshPart } from "@/lib/loadMesh";
import { SpeakerViewer, type Hover } from "./SpeakerViewer";

const { document: doc, acoustics, capture } = useSpeakerEditor();
const { data, view, tab, selection, layers, set, attempt, speakerId } = doc;
const { loaded, position, band } = acoustics;

const acoustic = computed(() => tab.value === "acoustic");
/** L'assistant de mesure reste ouvert derrière l'onglet physique, sans s'y montrer. */
const measuring = computed(() => acoustic.value && capture.active.value);
/** Chaque onglet ne dessine que ce qu'on y règle ; l'acoustique garde la caisse pour repère. */
const drawn = computed(() => {
  const { speaker, body, mesh, centreOfGravity, rigging, wavefront, microphones, balloon } = layers;
  return acoustic.value
    ? { body: speaker, mesh: speaker, centreOfGravity: false, rigging: false, origins: true, wavefront, microphones, balloon }
    : { body, mesh, centreOfGravity, rigging, origins: false, wavefront: false, microphones: false, balloon: false };
});
const shownBand = computed(() => (measuring.value ? capture.band.value : band.value));

const emit = defineEmits<{ model: [box: { size: Point3; center: Point3 } | null] }>();
const host = ref<HTMLElement>();
const hover = shallowRef<Hover | null>(null);
const parts = shallowRef<MeshPart[]>([]);
let viewer: SpeakerViewer | null = null;
let framed = "";

function setParts(now: MeshPart[]) {
  const before = parts.value;
  parts.value = now;
  push();
  before.forEach((p) => p.geometry.dispose());
}
let asked = 0;
watch(
  () => data.value?.mesh?.file,
  async (file) => {
    const mine = ++asked;
    const read = file ? await attempt(async () => loadMesh(file, await api.readSpeakerMesh(speakerId, file))) : null;
    if (mine === asked) setParts(read ?? []);
    else read?.forEach((p) => p.geometry.dispose());
  },
  { immediate: true },
);

function push() {
  if (!viewer || !view.value) return;
  const s = set.value;
  const current = !acoustic.value ? null : measuring.value ? capture.live.value : loaded.value;
  const shown = measuring.value
    ? { originId: capture.originId.value, symmetry: capture.mode.value === "bench" ? capture.plan.value.symmetry : "none" as const, position: capture.selected.value }
    : s
      ? current?.setId === s.id && { originId: s.originId, symmetry: s.symmetry, position: position.value }
      : current?.setId === null && { originId: null, symmetry: "none" as const, position: position.value };
  viewer.update({
    view: view.value,
    mesh: data.value?.mesh ?? null,
    parts: parts.value,
    layers: drawn.value,
    selection: selection.value,
    measured: (current && shown && { loaded: current, ...shown }) || null,
    placing: measuring.value
      ? {
          originId: capture.originId.value,
          mics: capture.points.value.map((p) => p.mic),
          // Des fichiers déjà lus ne sont pas « à faire ».
          done: capture.points.value.map((p) => p.done),
          selected: capture.selected.value,
          movable: capture.mode.value !== "bench" && !capture.running.value,
        }
      : null,
  });
  emit("model", viewer.modelBox());
  // Cadrer à l'ouverture, à l'arrivée d'un modèle et d'un premier ballon.
  const plan = capture.plan.value;
  const placed = measuring.value && [capture.mode.value, capture.points.value.length > 0, capture.mode.value === "bench" && plan.distanceM];
  const now = [view.value.id, parts.value.length > 0, !!current, placed].join();
  if (now === framed) return;
  if (framed) viewer.reframe();
  else viewer.setView("perspective");
  framed = now;
}

onMounted(() => {
  viewer = new SpeakerViewer(host.value!, {
    pick: (p) => {
      if (p?.kind === "position") (measuring.value ? capture.selected : position).value = p.index;
      // Pendant une mesure, un clic perdu sur la caisse ne ferme pas l'assistant.
      else if (measuring.value) return;
      // La caisse n'est qu'un repère dans l'onglet acoustique.
      else if (p && tabOf(p) === tab.value) selection.value = p;
    },
    hover: (h) => (hover.value = h),
    place: capture.place,
  });
  viewer.setBand(shownBand.value);
  push();
});
onBeforeUnmount(() => {
  viewer?.destroy();
  parts.value.forEach((p) => p.geometry.dispose());
});
watch([view, selection, drawn, loaded, position, () => data.value?.mesh, () => set.value?.originId], push);
watch([measuring, capture.live, capture.mode, capture.originId, capture.selected, capture.running], push);
watch(capture.points, push, { deep: true });
watch(shownBand, (b) => viewer?.setBand(b));
defineExpose({ setView: (p: ViewPreset) => viewer?.setView(p) });
</script>

<template>
  <div ref="host" class="relative h-full w-full overflow-hidden" @contextmenu.prevent>
    <Teleport to="body">
      <div
        v-if="hover"
        class="pointer-events-none fixed z-50 rounded-md border border-border bg-popover px-2 py-1 text-xs text-popover-foreground shadow-sm"
        :style="{ left: `${hover.clientX + 14}px`, top: `${hover.clientY + 14}px` }"
      >
        {{ hover.text }}
      </div>
    </Teleport>
  </div>
</template>
