// Les sources audio, rangées : les grappes d'un projet, et les enceintes seules par
// type.

import { computed } from "vue";
import { fromCabinet, fromSpeaker, SOURCE_KINDS } from "@/lib/sources";
import type { Cluster, Compartment, SpeakerModel } from "@/lib/types";
import { useCatalog } from "./useCatalog";

export function useSourceCatalog() {
  const { speakers, cabinets } = useCatalog();

  const singles = computed(() => [...speakers.value.map(fromSpeaker), ...cabinets.value.map(fromCabinet)]);
  const singleGroups = computed(() =>
    SOURCE_KINDS.map((k) => ({ ...k, sources: singles.value.filter((s) => s.kind === k.kind) })),
  );

  // Du plus petit au plus grand : le nom ne range pas, chacun a sa façon d'écrire.
  const bySize = (clusters: Cluster[], compartment: Compartment) =>
    clusters
      .filter((c) => c.compartment === compartment)
      .sort((a, b) => a.speakerModelIds.length - b.speakerModelIds.length);
  const groupClusters = (clusters: Cluster[]) => [
    { compartment: "flown" as const, plural: "Grappes suspendues", clusters: bySize(clusters, "flown") },
    { compartment: "stacked" as const, plural: "Stacks", clusters: bySize(clusters, "stacked") },
  ];

  /** « 8 × ISOPHASE + 4 × CCA », dans l'ordre de montage. `known` : les enceintes
   * du projet d'où vient la grappe. */
  function composition(cluster: Cluster, known: SpeakerModel[] = []): string {
    const counts = new Map<string, number>();
    cluster.speakerModelIds.forEach((id) => counts.set(id, (counts.get(id) ?? 0) + 1));
    const name = (id: string) => [...known, ...speakers.value].find((s) => s.id === id)?.name ?? "enceinte supprimée";
    return [...counts].map(([id, n]) => `${n} × ${name(id)}`).join(" + ");
  }

  const single = (id: string) => singles.value.find((s) => s.id === id);

  return { singles, singleGroups, groupClusters, composition, single };
}
