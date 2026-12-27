// L'éditeur de grappe, sans rien savoir de l'écran qui le montre : formulaire,
// résultat live, accroche, chaîne et bumper.
//
// L'ordre des appels compte — c'est l'ordre dans lequel les `watch` sont posés,
// et le recalcul live doit venir en dernier, une fois que les corrections
// automatiques (chaîne, bumper) sont en place.

import { computed, reactive } from "vue";
import type { Catalog } from "@/composables/useCatalog";
import type { Cluster } from "@/lib/types";
import type { FormState } from "../types";
import { clusterFromForm, formFromCluster, newCluster } from "./clusterForm";
import { useBumperChoice } from "./useBumperChoice";
import { useClusterResult } from "./useClusterResult";
import { useRigging } from "./useRigging";
import { useSpeakerChain } from "./useSpeakerChain";

/** `placedHeight` : hauteur du bumper imposée par le projet, mm. Elle remplace
 * celle de la grappe dans le calcul, sans la modifier. */
export function useClusterEditor(catalog: Catalog, placedHeight: () => number | null = () => null) {
  const form = reactive<FormState>(formFromCluster(newCluster([], [])));
  const result = useClusterResult();
  const rigging = useRigging(form, result);
  const chain = useSpeakerChain(form, result, catalog);
  const bumper = useBumperChoice(form, chain.referenceModel, catalog);

  /** La grappe telle qu'éditée. */
  const cluster = computed(() => clusterFromForm(form, rigging.pullBackForced.value));
  /** Celle qu'on calcule et qu'on montre. */
  const placed = computed<Cluster>(() => ({
    ...cluster.value,
    bumperHeight: placedHeight() ?? cluster.value.bumperHeight,
  }));
  result.startLiveRecompute(placed, catalog.equipment);

  function load(c: Cluster) {
    Object.assign(form, formFromCluster(c));
    chain.settle();
    bumper.settle();
    result.forgetLastBumperView();
  }

  return { form, cluster, placed, result, rigging, chain, bumper, load };
}

export type ClusterEditor = ReturnType<typeof useClusterEditor>;
