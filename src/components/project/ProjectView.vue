<script setup lang="ts">
// Le projet ouvert et ses deux vues : la salle et ses grappes. Dans la salle, les
// objets sont à gauche, la 3D et les charges au centre, les réglages à droite. Ce
// fichier ne fait qu'assembler ; l'état vit dans les composables.
import { computed, onMounted, watch } from "vue";
import { useRoute } from "vue-router";
import ActionMenu from "@/components/common/ActionMenu.vue";
import LoadingNotice from "@/components/common/LoadingNotice.vue";
import ArrayViewer from "@/components/array-viewer/ArrayViewer.vue";
import { provideEditor } from "@/components/cluster-editor/context";
import { Button } from "@/components/ui/button";
import { provideCatalog } from "@/composables/useCatalog";
import { usePanels } from "@/composables/usePanels";
import { shareLoadsProject } from "@/composables/useLoadsProject";
import ClustersPage from "./clusters/ClustersPage.vue";
import { useLayerShortcuts } from "./composables/useLayerShortcuts";
import { useLayout } from "./composables/useLayout";
import { useListening } from "./composables/useListening";
import { useMount } from "./composables/useMount";
import { usePrediction } from "./composables/usePrediction";
import { fileName, useProject } from "./composables/useProject";
import { useProjectCommands } from "./composables/useProjectCommands";
import { useProjectMenus } from "./composables/useProjectMenus";
import { provideProject } from "./context";
import DisplayBar from "./overlays/DisplayBar.vue";
import LevelLegend from "./overlays/LevelLegend.vue";
import ListeningBar from "./overlays/ListeningBar.vue";
import PointSpectrum from "./overlays/PointSpectrum.vue";
import AddSourceDialog from "./panels/AddSourceDialog.vue";
import ExamplesDialog from "./panels/ExamplesDialog.vue";
import ImportClustersDialog from "./panels/ImportClustersDialog.vue";
import MovedNotice from "./panels/MovedNotice.vue";
import ObjectTree from "./panels/ObjectTree.vue";
import SidePanel from "./panels/SidePanel.vue";
import SceneCanvas from "./viewer/SceneCanvas.vue";

const project = useProject();
const { scene, shownArray, loaded, error: projectError } = project;
const route = useRoute();
const page = computed(() => (route.path === "/project/clusters" ? "clusters" : "room"));
const mount = useMount(project, () => page.value === "room");
const prediction = usePrediction(scene, project.equipment, () => shownArray.value?.id ?? null);
// Choisir un micro, dans la liste ou en 3D, y lit la réponse et y place l'écoute. Elle y reste
// ensuite : on règle une source en regardant la courbe.
watch(project.layers.picked, () => {
  const target = project.selection.value;
  if (target?.kind === "mic") prediction.probeMic(target.id);
});
const layout = useLayout();
const panels = usePanels();
const listening = useListening(project, prediction, () => page.value === "room" && layout.center !== "loads");
const context = { project, mount, prediction, listening, layout };
provideProject(context);
provideCatalog(project.catalog);
shareLoadsProject(() => {
  // Le projet se charge : rien à dire d'ici là.
  if (!loaded.value) return undefined;
  if (!scene.value) return null;
  return { name: fileName(project.path.value!), clusters: scene.value.clusters, equipment: project.equipment.value };
});
const { objectMenu } = useProjectMenus(context);
provideEditor(mount.editor);
useLayerShortcuts(project, () => page.value === "room");
const { examples } = useProjectCommands(project, layout);

const { result, error } = prediction;
const { active: listens } = listening;
const { form, placed } = mount.editor;
const { result: loads, error: loadsError } = mount.editor.result;
const message = computed(() => projectError.value ?? error.value);

onMounted(project.init);
</script>

<template>
  <div class="relative flex h-full">
    <ExamplesDialog v-model:open="examples" />
    <MovedNotice class="absolute top-3 left-1/2 z-10 -translate-x-1/2" />
    <template v-if="scene">
      <AddSourceDialog />
      <ImportClustersDialog />
    </template>
    <p
      v-if="scene && page !== 'room' && projectError" role="alert"
      class="absolute bottom-3 left-1/2 z-10 max-w-lg -translate-x-1/2 rounded-lg border border-destructive/40 bg-card p-2.5 text-xs wrap-anywhere text-destructive"
    >
      {{ projectError }}
    </p>
    <ClustersPage v-if="scene && page === 'clusters'" class="min-w-0 flex-1" />
    <!-- La salle reste montée : la caméra reste où on l'a laissée. -->
    <div v-show="!scene || page === 'room'" class="flex min-w-0 flex-1">
      <aside v-if="panels.room.left" class="flex w-80 shrink-0 flex-col border-r border-border bg-card">
        <ObjectTree />
      </aside>

      <template v-if="scene">
        <div class="flex min-w-0 flex-1 flex-col">
          <DisplayBar />
          <ListeningBar v-if="listens && layout.center !== 'loads'" />
          <div class="flex min-h-0 flex-1">
            <!-- Gardée montée : la caméra reste où on l'a laissée. -->
            <div v-show="layout.center !== 'loads'" class="relative min-w-0 flex-1">
              <SceneCanvas />
              <LevelLegend class="absolute top-3 left-3" />
              <PointSpectrum class="absolute right-3 bottom-3" />
              <p
                v-if="message"
                role="alert"
                class="absolute top-3 right-32 max-w-sm rounded-lg border border-destructive/40 bg-card p-2.5 text-xs wrap-anywhere text-destructive"
              >
                {{ message }}
                <Button v-if="project.refused.value" size="xs" variant="ghost" class="mt-1 block" @click="project.refused.value = null">Fermer</Button>
              </p>
              <details class="absolute bottom-3 left-3 max-w-md rounded-lg border border-border bg-card/95 p-2.5 text-xs">
                <summary class="cursor-pointer font-medium text-status-warn">Prédiction provisoire</summary>
                <ul class="mt-2 flex list-disc flex-col gap-1 pl-4 text-muted-foreground">
                  <li v-for="a in result?.assumptions" :key="a">{{ a }}</li>
                </ul>
              </details>
            </div>
            <div
              v-if="layout.center !== 'room' && page === 'room'"
              class="flex min-w-0 flex-1 flex-col p-2"
              :class="layout.center === 'both' ? 'border-l border-border' : ''"
            >
              <template v-if="shownArray">
                <p class="truncate px-1 pb-1.5 text-xs text-muted-foreground">
                  Charges de <span class="font-medium text-foreground">{{ shownArray.name }}</span> · {{ form.name }}
                </p>
                <ActionMenu :items="() => objectMenu({ kind: 'array', id: shownArray!.id })">
                  <div v-if="loads" class="min-h-0 flex-1">
                    <ArrayViewer
                      :result="loads"
                      :cluster="placed"
                      :compartment="form.compartment"
                      :view-key="shownArray.id"
                      class="h-full"
                    />
                  </div>
                  <p v-else class="flex flex-1 items-center justify-center p-6 text-center text-sm text-destructive">
                    {{ loadsError }}
                  </p>
                </ActionMenu>
              </template>
              <p v-else class="flex flex-1 items-center justify-center p-6 text-center text-sm text-muted-foreground">
                Ajoute une grappe pour voir ses charges.
              </p>
            </div>
          </div>
        </div>
        <SidePanel v-if="panels.room.right" />
      </template>

      <div v-else class="flex flex-1 flex-col items-center justify-center gap-3 text-sm text-muted-foreground">
        <template v-if="loaded">
          <p>Un projet réunit la salle, les grappes, leur accroche et le réglage du son.</p>
          <div class="flex gap-2">
            <Button @click="project.create">Nouveau projet</Button>
            <Button variant="outline" @click="project.pick">Ouvrir…</Button>
            <Button variant="outline" @click="examples = true">Projets d'exemple…</Button>
          </div>
          <p v-if="projectError" role="alert" class="text-destructive">{{ projectError }}</p>
        </template>
        <LoadingNotice v-else label="Ouverture du projet…" />
      </div>
    </div>
  </div>
</template>
