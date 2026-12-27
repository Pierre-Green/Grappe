// Rapport agrégé, calculé par grappe-rigging sur les grappes d'un projet.

import { ref, watch } from "vue";
import { useCatalog } from "@/composables/useCatalog";
import { api } from "@/lib/api";
import type { AggregateReport, Cluster } from "@/lib/types";

export function useAggregateReport(clusters: () => Cluster[]) {
  const { equipment } = useCatalog();
  const report = ref<AggregateReport | null>(null);
  const error = ref<string | null>(null);
  let latest = 0;

  watch(
    () => {
      const own = equipment();
      return JSON.stringify([clusters(), own?.speakers, own?.bumpers, own?.bumperBars]);
    },
    async () => {
      const mine = ++latest;
      const own = equipment();
      try {
        const r = await api.computeAggregateReport(clusters(), own);
        if (mine === latest) [report.value, error.value] = [r, null];
      } catch (e) {
        if (mine === latest) [report.value, error.value] = [null, String(e)];
      }
    },
    { immediate: true },
  );

  return { report, error };
}
