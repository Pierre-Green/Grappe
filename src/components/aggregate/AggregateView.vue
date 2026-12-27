<script setup lang="ts">
// Agrégat de toutes les grappes du projet, posées ou non, compartiment par compartiment.
// Ce fichier ne fait qu'assembler : le rapport vient de `useAggregateReport`.
import ProvisionalLoads from "@/components/part-editor/ProvisionalLoads.vue";
import type { Cluster } from "@/lib/types";
import { useAggregateReport } from "./composables/useAggregateReport";
import ImpossibleClusters from "./panels/ImpossibleClusters.vue";
import CompartmentSection from "./panels/CompartmentSection.vue";

const props = defineProps<{ clusters: Cluster[] }>();
const { report, error } = useAggregateReport(() => props.clusters);
</script>

<template>
  <!-- La coquille de l'application est en `overflow-hidden` et donne une
       hauteur fixe à `main` : c'est donc à chaque page de défiler. -->
  <div class="flex h-full flex-col gap-6 overflow-y-auto p-4">
    <p v-if="error" class="text-sm text-destructive">{{ error }}</p>

    <p v-if="clusters.length === 0" class="text-sm text-muted-foreground">
      Les charges se calculent sur les grappes du projet, et il n'en a pas encore.
    </p>
    <template v-else-if="report">
      <ProvisionalLoads :names="report.toConfirm" :without-hardware="report.withoutHardware" />
      <ImpossibleClusters v-if="report.impossibleClusters.length > 0" :clusters="report.impossibleClusters" />
      <CompartmentSection title="Compartiment suspendu" :compartment="report.flown" />
      <CompartmentSection title="Compartiment stack" :compartment="report.stacked" />
    </template>
  </div>
</template>
