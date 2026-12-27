// Les modèles 3D des enceintes que montre le projet, chargés une fois chacun.
import { computed, onUnmounted, shallowRef, watch, type Ref } from "vue";
import type * as THREE from "three";
import { lightGeometry } from "@/lib/lightModel";
import { readEmbedded } from "@/lib/speakerModel";
import type { Equipment, PredictionResult } from "@/lib/types";

export function useSpeakerModels(result: Ref<PredictionResult | null>, equipment: Ref<Equipment>) {
  /** Par identifiant d'enceinte ; absent : la caisse simplifiée le remplace. */
  const models = shallowRef(new Map<string, THREE.BufferGeometry>());
  /** Empreinte du fichier montré, ou en cours de lecture. */
  const known = new Map<string, string | null>();
  /** Lus ou refusés, par enceinte et empreinte. */
  const settled = shallowRef(new Set<string>());
  let stopped = false;

  async function load(id: string, file: string | null) {
    known.set(id, file);
    let geometry: THREE.BufferGeometry | null = null;
    if (file) {
      try {
        geometry = lightGeometry(await readEmbedded(file));
      } catch (e) {
        console.warn(`modèle 3D de ${id} :`, e);
      }
    }
    // Un autre fichier a pu être choisi pendant la lecture.
    if (stopped || known.get(id) !== file) return geometry?.dispose();
    const before = models.value.get(id);
    const next = new Map(models.value);
    if (geometry) next.set(id, geometry);
    else next.delete(id);
    models.value = next;
    settled.value = new Set(settled.value).add(JSON.stringify([id, file]));
    before?.dispose();
  }

  const shown = computed(() => {
    const r = result.value;
    const boxes = r ? [...r.arrays.flatMap((a) => a.boxes), ...r.cabinets.flatMap((c) => c.boxes)] : [];
    const light = (id: string) => equipment.value.folders.find((f) => f.data.speakerId === id)?.mesh?.light ?? null;
    return JSON.stringify([...new Set(boxes.map((b) => b.modelId))].sort().map((id) => [id, light(id)]));
  });
  /** Il en reste à lire. */
  const loading = computed(() =>
    (JSON.parse(shown.value) as [string, string | null][]).some((m) => m[1] && !settled.value.has(JSON.stringify(m))),
  );
  watch(shown, (now) => {
    for (const [id, file] of JSON.parse(now) as [string, string | null][]) {
      if ((known.get(id) ?? null) !== file) void load(id, file);
    }
  }, { immediate: true });
  onUnmounted(() => {
    stopped = true;
    models.value.forEach((g) => g.dispose());
  });
  return { models, loading };
}
