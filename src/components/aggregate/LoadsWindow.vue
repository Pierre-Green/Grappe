<script setup lang="ts">
// La fenêtre des charges dimensionnantes. Elle suit le projet ouvert dans la fenêtre
// principale.
import { watch } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { makeCatalog, provideCatalog } from "@/composables/useCatalog";
import { useLoadsProject } from "@/composables/useLoadsProject";
import AggregateView from "./AggregateView.vue";

const project = useLoadsProject();
provideCatalog(makeCatalog(() => project.value?.equipment ?? null));

watch(() => project.value?.name, (name) => {
  void getCurrentWindow().setTitle(["Charges dimensionnantes", name].filter(Boolean).join(" — ")).catch(console.error);
});
</script>

<template>
  <AggregateView v-if="project" :clusters="project.clusters" />
  <p v-else-if="project === null" class="flex h-full items-center justify-center p-6 text-center text-sm text-muted-foreground">
    Ouvre un projet dans la fenêtre principale pour voir ses charges dimensionnantes.
  </p>
</template>
