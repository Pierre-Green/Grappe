// Le matériel du projet : ses propres copies des pièces qu'il utilise, prises dans la
// bibliothèque au moment où on les ajoute. Elles ne changent ensuite que sur demande.

import { computed, onUnmounted, ref, shallowRef, watch, type Ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { noEquipment } from "@/composables/useCatalog";
import type { History } from "@/composables/useHistory";
import { api } from "@/lib/api";
import { lightModel } from "@/lib/lightModel";
import type { Difference, Equipment, EquippedScene, MeshPlacement, Scene } from "@/lib/types";
import {
  useBumperBarModelsStore, useBumperModelsStore, useCabinetsStore, useMaterialsStore, useSpeakerModelsStore, useTargetsStore,
} from "@/stores/library";

/** Modèles déjà allégés depuis le lancement. Plusieurs enceintes partagent souvent le
 * même, et un projet pas encore modifié ne garde pas le sien. */
const lightened = new Map<string, Promise<string>>();
function lighten(speakerId: string, source: string, placement: MeshPlacement): Promise<string> {
  const { unitMm, rotationDeg, offsetMm } = placement;
  const key = JSON.stringify([source, unitMm, rotationDeg, offsetMm]);
  const known = lightened.get(key);
  if (known) return known;
  const job = (async () => {
    const bytes = await api.readSpeakerMesh(speakerId, placement.file);
    return api.storeProjectFile((await lightModel({ bytes, placement })).glb);
  })();
  job.catch(() => lightened.delete(key));
  lightened.set(key, job);
  return job;
}

/** `changed` : à enregistrer. */
export function useProjectEquipment(scene: Ref<Scene | null>, history: History, changed: () => void) {
  const equipment = shallowRef<Equipment>(noEquipment());
  const differences = ref<Difference[]>([]);
  const error = ref<string | null>(null);

  const equipped = (s: Scene): EquippedScene => ({ ...s, equipment: equipment.value });
  function set(next: Equipment) {
    if (JSON.stringify(next) === JSON.stringify(equipment.value)) return;
    equipment.value = next;
    changed();
  }

  // Une demande à la fois : chacune part du matériel que rend la précédente.
  let queue: Promise<void> = Promise.resolve();
  function enqueue(job: (still: () => boolean) => Promise<void>) {
    const asked = scene.value;
    const still = () => !!asked && scene.value === asked;
    queue = queue.then(async () => {
      if (!still()) return;
      try {
        await job(still);
        error.value = null;
      } catch (e) {
        if (still()) error.value = `Matériel du projet : ${e}`;
      }
    });
    return queue;
  }

  /** Matériel d'un autre projet, d'où viennent les grappes qu'on ajoute. */
  let offered: Equipment | null = null;
  const offer = (from: Equipment) => (offered = from);

  const complete = () =>
    enqueue(async (still) => {
      const extra = offered;
      offered = null;
      const next = await api.equipProject(equipped(scene.value!), extra);
      if (still()) set(next);
    });

  /** Modèles que la bibliothèque n'a pas pu donner : ne pas insister. */
  const failed = new Set<string>();
  /** Allège et embarque les modèles 3D qui ne le sont pas encore. */
  const lightenAll = () =>
    enqueue(async (still) => {
      for (const { data, mesh } of equipment.value.folders) {
        if (!mesh || mesh.light || !data.mesh || failed.has(mesh.source)) continue;
        let light: string;
        try {
          light = await lighten(data.speakerId, mesh.source, data.mesh);
        } catch (e) {
          // Une boîte montre l'enceinte ; l'éditeur d'enceinte dit ce qui ne va pas.
          console.warn(`modèle 3D de ${data.speakerId} :`, e);
          failed.add(mesh.source);
          continue;
        }
        if (!still()) return;
        const folders = equipment.value.folders.map((f) =>
          f.data.speakerId === data.speakerId && f.mesh ? { ...f, mesh: { ...f.mesh, light } } : f,
        );
        set({ ...equipment.value, folders });
      }
    });

  const compare = () =>
    enqueue(async (still) => {
      const found = await api.compareEquipment(equipment.value);
      if (still()) differences.value = found;
    });

  /** Prend la version de la bibliothèque. S'annule comme le reste. */
  const update = (ids: string[]) =>
    enqueue(async (still) => {
      const next = await api.updateEquipment(equipment.value, ids);
      if (!still()) return;
      const [before, after] = [JSON.stringify(equipment.value), JSON.stringify(next)];
      history.record({ key: "equipment", before, after, apply: (snapshot) => set(JSON.parse(snapshot)) });
      set(next);
    });

  /** Le matériel d'un projet qu'on ouvre, avec sa scène. */
  function load(opened: Equipment) {
    equipment.value = opened;
    differences.value = [];
    error.value = null;
    offered = null;
  }

  const needs = computed(() => {
    const s = scene.value;
    if (!s) return "";
    const parts = [...s.clusters.flatMap((c) => [...c.speakerModelIds, c.bumperModelId]), ...s.cabinets.map((c) => c.modelId)];
    const materials = [s.groundMaterialId, ...s.scenery.map((m) => m.materialId)];
    return JSON.stringify([[...new Set(parts)].sort(), s.target?.groupId, [...new Set(materials)].sort()]);
  });
  watch([scene, needs], () => void complete());
  watch([scene, equipment], () => {
    void lightenAll();
    void compare();
  });
  // La bibliothèque change dans une autre page, ou dans l'éditeur d'enceinte.
  const stores = [useSpeakerModelsStore(), useBumperModelsStore(), useBumperBarModelsStore(), useCabinetsStore(), useTargetsStore(), useMaterialsStore()];
  watch(stores.map((s) => () => s.items), () => void compare());
  const heard = listen("speaker-data-saved", () => {
    failed.clear();
    void compare();
  });
  onUnmounted(() => void heard.then((stop) => stop()));

  return { equipment, differences, error, equipped, offer, update, load };
}
