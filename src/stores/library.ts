// Tout ce qui vient du dossier de données. Tout appartient à l'utilisateur, sauf ce
// qui est livré avec le logiciel (voir `builtins`).

import { defineStore } from "pinia";
import { ref, type Ref } from "vue";
import { api } from "@/lib/api";

interface Named {
  id: string;
  name: string;
}

/** Trié par nom, « 8u » avant « 12u ». */
const sorted = <T extends Named>(items: T[]) =>
  [...items].sort((a, b) => a.name.localeCompare(b.name, "fr", { numeric: true }));

function editableStore<T extends Named>(
  name: string,
  list: () => Promise<T[]>,
  write: (item: T) => Promise<void>,
  erase: (id: string) => Promise<void>,
) {
  return defineStore(name, () => {
    const items = ref([]) as Ref<T[]>;
    async function fetchAll() {
      items.value = sorted(await list());
    }
    /** La liste est mise à jour sans la relire : l'enregistrement est
     * automatique, donc fréquent. */
    async function save(item: T) {
      await write(item);
      items.value = sorted([...items.value.filter((x) => x.id !== item.id), item]);
    }
    async function remove(id: string) {
      await erase(id);
      items.value = items.value.filter((x) => x.id !== id);
    }
    return { items, fetchAll, save, remove };
  });
}

export const useSpeakerModelsStore = editableStore("speakerModels", api.listSpeakerModels, api.saveSpeakerModel, api.deleteSpeakerModel);
export const useBumperModelsStore = editableStore("bumperModels", api.listBumperModels, api.saveBumperModel, api.deleteBumperModel);
export const useBumperBarModelsStore = editableStore("bumperBarModels", api.listBumperBarModels, api.saveBumperBarModel, api.deleteBumperBarModel);
export const useCabinetsStore = editableStore("cabinets", api.listCabinets, api.saveCabinet, api.deleteCabinet);
export const useTargetsStore = editableStore("targets", api.listTargets, api.saveTarget, api.deleteTarget);
/** De quoi sont faits les objets 3D. */
export const useMaterialsStore = editableStore("materials", api.listMaterials, api.saveMaterial, api.deleteMaterial);
/** Les morceaux à écouter dans la salle. */
export const useSoundsStore = editableStore("sounds", api.listSounds, api.saveSound, api.deleteSound);

/** La bibliothèque entière. Les éditeurs ont chacun leur fenêtre, donc leur copie. */
export const fetchLibrary = () =>
  Promise.all(
    [useSpeakerModelsStore(), useBumperModelsStore(), useBumperBarModelsStore(), useCabinetsStore(), useTargetsStore(), useMaterialsStore(), useSoundsStore()].map((s) =>
      s.fetchAll(),
    ),
  );
