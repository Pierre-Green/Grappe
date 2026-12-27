<script setup lang="ts">
// La vignette 3D d'une ligne de la bibliothèque, dessinée quand elle arrive à l'écran.
import { computed, ref, watch } from "vue";
import { useElementVisibility, usePreferredDark } from "@vueuse/core";
import { useCatalog } from "@/composables/useCatalog";
import { api } from "@/lib/api";
import { useModelRevision } from "@/lib/speakerModel";
import { bumperSolid, carried, clusterSolid, sourceSolid, type SolidBox } from "./solids";
import SideDrawing, { type Shape } from "./SideDrawing.vue";
import { barShapes, type Previewed } from "./useSourcePreview";

const props = defineProps<{ target: NonNullable<Previewed> }>();
const { speakers, equipment } = useCatalog();
const revision = useModelRevision();
const dark = usePreferredDark();
const host = ref<HTMLElement>();
const visible = useElementVisibility(host);
const image = ref<string | null>(null);
/** Une barre n'a pas d'épaisseur dans sa fiche : son profil suffit. */
const shapes = ref<Shape[]>([]);

const pieces = () => ({ speakers: speakers.value, equipment: equipment() });
async function solid(): Promise<SolidBox[]> {
  const t = props.target;
  if ("cluster" in t) return clusterSolid(t.cluster, await api.computeClusterResult(t.cluster, equipment()), pieces());
  if ("bumper" in t) return bumperSolid(t.bumper, pieces());
  return "single" in t ? sourceSolid(t.single, pieces()) : [];
}
/** Une grappe et un bumper dépendent aussi des enceintes qu'ils portent. */
const key = computed(() => {
  const t = props.target;
  const ids = "cluster" in t ? t.cluster.speakerModelIds : "bumper" in t ? carried(t.bumper, speakers.value).map((s) => s.id) : [];
  const id = "single" in t ? [t.single.id] : ids;
  const lights = equipment()?.folders.filter((f) => id.includes(f.data.speakerId)).map((f) => f.mesh?.light);
  return JSON.stringify([t, speakers.value.filter((s) => ids.includes(s.id)), lights, revision.value, dark.value]);
});

watch(
  [key, visible],
  async ([now, seen]) => {
    if (!seen) return;
    const still = () => key.value === now;
    const t = props.target;
    if ("bar" in t) {
      const next = await barShapes(t.bar);
      if (still()) shapes.value = next;
      return;
    }
    const { thumbnail } = await import("./thumbnails");
    // Une grappe impossible n'a pas de forme : sa fiche dit pourquoi.
    await thumbnail(now, solid, pieces(), () => visible.value && still(), (next) => still() && (image.value = next)).catch(() => {});
  },
  { immediate: true },
);
</script>

<template>
  <div ref="host" class="h-11 w-14 shrink-0" aria-hidden="true">
    <img v-if="image" :src="image" alt="" draggable="false" class="h-full w-full" />
    <SideDrawing v-else-if="shapes.length > 0" :shapes="shapes" label="" />
  </div>
</template>
