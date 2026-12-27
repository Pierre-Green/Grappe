<script setup lang="ts">
// Poser le modèle 3D dans le repère de l'enceinte.
import { computed } from "vue";
import NumField from "@/components/common/NumField.vue";
import { Button } from "@/components/ui/button";
import { decimal } from "@/lib/format";
import type { Point3 } from "@/lib/types";
import { useSpeakerEditor } from "../context";

const props = defineProps<{ box: { size: Point3; center: Point3 } | null }>();
const { document: doc } = useSpeakerEditor();
const { data, view } = doc;
const mesh = computed(() => data.value?.mesh);
const AXES = ["x", "y", "z"];
const round = (v: number) => Math.round(v * 100) / 100;
function centre() {
  const b = props.box;
  if (b && mesh.value) mesh.value.offsetMm = mesh.value.offsetMm.map((v, i) => round(v - b.center[i])) as Point3;
}
/** Profondeur, largeur, hauteur : dans l'ordre x, y, z. */
const sheet = computed<Point3>(() => {
  const [w, h, d] = view.value!.sizeMm;
  return [d, w, h];
});
const size = (p: Point3) => p.map((v) => decimal(v, 0)).join(" × ");
</script>

<template>
  <div v-if="mesh" class="flex flex-col gap-4 text-sm">
    <h2 class="font-semibold">Modèle 3D</h2>
    <NumField v-model="mesh.unitMm" label="Une unité du fichier" unit="mm" :step="1" :min="0.001" :max="1000" />
    <fieldset class="grid grid-cols-3 gap-2">
      <legend class="mb-1.5 text-xs font-medium">Rotation</legend>
      <NumField v-for="(a, i) in AXES" :key="a" v-model="mesh.rotationDeg[i]" :label="`Autour de ${a}`" unit="°" :step="90" :min="-360" :max="360" />
    </fieldset>
    <fieldset class="grid grid-cols-3 gap-2">
      <legend class="mb-1.5 text-xs font-medium">Décalage</legend>
      <NumField v-for="(a, i) in AXES" :key="a" v-model="mesh.offsetMm[i]" :label="a" unit="mm" :step="1" :min="-100000" :max="100000" />
    </fieldset>
    <dl v-if="box" class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 tabular-nums">
      <dt class="text-muted-foreground">Modèle</dt><dd>{{ size(box.size) }} mm</dd>
      <dt class="text-muted-foreground">Fiche</dt><dd>{{ size(sheet) }} mm</dd>
    </dl>
    <p class="text-xs text-muted-foreground">Profondeur × largeur × hauteur. Si les deux ne se ressemblent pas, revois l'unité ou la rotation.</p>
    <div class="flex flex-wrap gap-2">
      <Button size="sm" variant="outline" :disabled="!box" @click="centre">Centrer sur la caisse</Button>
      <Button size="sm" variant="outline" @click="doc.importMesh">Remplacer</Button>
      <Button size="sm" variant="ghost" @click="data!.mesh = null">Retirer</Button>
    </div>
  </div>
</template>
