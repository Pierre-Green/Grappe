<script setup lang="ts">
// La pièce montée sur une vraie enceinte, placée par le solveur.
import { shallowRef, watch } from "vue";
import ArrayViewer from "@/components/array-viewer/ArrayViewer.vue";
import { api } from "@/lib/api";
import type { Cluster, ClusterResult, Equipment } from "@/lib/types";

const props = defineProps<{ cluster: Cluster | null; equipment: Equipment; empty: string }>();
const shown = shallowRef<{ cluster: Cluster; result: ClusterResult } | null>(null);
const failure = shallowRef<string | null>(null);
// Une réponse en retard ne remplace pas la suivante.
let latest = 0;
watch(
  () => [props.cluster, props.equipment] as const,
  async ([cluster, equipment]) => {
    const mine = ++latest;
    if (!cluster) return void ([shown.value, failure.value] = [null, null]);
    try {
      const result = await api.computeClusterResult(cluster, equipment);
      if (mine === latest) [shown.value, failure.value] = [{ cluster, result }, null];
    } catch (e) {
      if (mine === latest) [shown.value, failure.value] = [null, String(e)];
    }
  },
  { immediate: true },
);
</script>

<template>
  <ArrayViewer v-if="shown" :result="shown.result" :compartment="shown.cluster.compartment" :view-key="shown.cluster.id" preview />
  <div v-else class="flex h-full items-center justify-center p-8 text-center text-sm" :role="failure ? 'alert' : undefined">
    <p class="max-w-md" :class="failure ? 'text-destructive' : 'text-muted-foreground'">{{ failure ?? (cluster ? "" : empty) }}</p>
  </div>
</template>
