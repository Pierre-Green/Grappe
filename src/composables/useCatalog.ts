// Les pièces disponibles. Dans un projet, les siennes passent avant celles de la
// bibliothèque : une même enceinte n'y a qu'une version, celle qui a servi au calcul.

import { computed, inject, provide, type InjectionKey } from "vue";
import type { Equipment } from "@/lib/types";
import { useBumperModelsStore, useCabinetsStore, useMaterialsStore, useSpeakerModelsStore, useTargetsStore } from "@/stores/library";

/** Matériel d'un projet qui n'en a pas encore. */
export const noEquipment = (): Equipment => ({
  speakers: [], bumpers: [], bumperBars: [], adapters: [], cabinets: [], targets: [], materials: [], folders: [],
});

const byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name, "fr", { numeric: true });
function merged<T extends { id: string; name: string }>(own: T[] | undefined, library: T[]): T[] {
  if (!own?.length) return library;
  return [...own, ...library.filter((x) => !own.some((o) => o.id === x.id))].sort(byName);
}

/** `equipment` : les pièces du projet. `null` hors d'un projet. */
export function makeCatalog(equipment: () => Equipment | null) {
  const [speakers, bumpers] = [useSpeakerModelsStore(), useBumperModelsStore()];
  const [cabinets, targets, materials] = [useCabinetsStore(), useTargetsStore(), useMaterialsStore()];
  return {
    speakers: computed(() => merged(equipment()?.speakers, speakers.items)),
    bumpers: computed(() => merged(equipment()?.bumpers, bumpers.items)),
    cabinets: computed(() => merged(equipment()?.cabinets, cabinets.items)),
    targets: computed(() => merged(equipment()?.targets, targets.items)),
    materials: computed(() => merged(equipment()?.materials, materials.items)),
    /** À joindre à chaque calcul. */
    equipment,
  };
}
export type Catalog = ReturnType<typeof makeCatalog>;

const key: InjectionKey<Catalog> = Symbol("catalog");
export const provideCatalog = (catalog: Catalog) => provide(key, catalog);
/** Le catalogue du projet affiché ; ailleurs, la bibliothèque. */
export const useCatalog = () => inject(key, () => makeCatalog(() => null), true);
