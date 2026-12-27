<script setup lang="ts">
// Pont entre l'aperçu et `SourceViewer`. La caisse se montre tout de suite, son modèle 3D
// la remplace une fois lu.
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useCatalog } from "@/composables/useCatalog";
import { speakerModel, useModelRevision } from "@/lib/speakerModel";
import type { LightModel } from "@/lib/lightModel";
import type { SolidBox } from "./solids";
import { SourceViewer } from "./SourceViewer";

/** `id` : la pièce montrée. En changer recadre. */
const props = defineProps<{ id: string; boxes: SolidBox[]; label: string }>();
const { equipment } = useCatalog();
const revision = useModelRevision();
const host = ref<HTMLElement>();
let viewer: SourceViewer | null = null;
let framed = "";
let models = new Map<string, LightModel>();
let latest = 0;

async function show() {
  const mine = ++latest;
  const { boxes, id } = props;
  const wanted = [...new Set(boxes.flatMap((b) => (b.speaker ? [b.speaker.id] : [])))];
  // Même pièce, cotes changées : garder son modèle évite de revoir la caisse.
  if (framed !== id) models = new Map();
  viewer?.update(boxes, models, framed !== id);
  framed = id;
  const read = await Promise.all(wanted.map(async (w) => [w, await speakerModel(w, equipment())] as const));
  if (mine !== latest) return;
  models = new Map(read.flatMap(([w, m]) => (m ? [[w, m] as const] : [])));
  viewer?.update(boxes, models, false);
}
onMounted(() => {
  viewer = new SourceViewer(host.value!);
  void show();
});
watch([() => props.boxes, revision], show);
onBeforeUnmount(() => {
  latest++;
  viewer?.destroy();
  viewer = null;
});
</script>

<template>
  <div ref="host" role="img" :aria-label="label" class="h-full w-full cursor-grab overflow-hidden active:cursor-grabbing" />
</template>
