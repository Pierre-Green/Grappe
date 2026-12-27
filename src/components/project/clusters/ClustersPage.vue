<script setup lang="ts">
// Les grappes et stacks du projet, à monter et vérifier hors de la salle.
import { computed } from "vue";
import ArrayViewer from "@/components/array-viewer/ArrayViewer.vue";
import FrameExport from "@/components/cluster-editor/panels/FrameExport.vue";
import GeneralFields from "@/components/cluster-editor/panels/GeneralFields.vue";
import RiggingPanel from "@/components/cluster-editor/panels/RiggingPanel.vue";
import SpeakerChain from "@/components/cluster-editor/panels/SpeakerChain.vue";
import SaveStatus from "@/components/common/SaveStatus.vue";
import { Separator } from "@/components/ui/separator";
import { usePanels } from "@/composables/usePanels";
import { useProjectContext } from "../context";
import MountError from "../panels/MountError.vue";
import ClusterList from "./ClusterList.vue";

const { project, mount } = useProjectContext();
const panels = usePanels();
const { cluster } = mount;
const { form, placed } = mount.editor;
const { result, error } = mount.editor.result;
const used = computed(() => (cluster.value ? project.placedWith(cluster.value.id).map((a) => a.name).join(", ") : ""));
</script>

<template>
  <div class="flex h-full">
    <aside v-if="panels.clusters.left" class="w-72 shrink-0 overflow-y-auto border-r border-border bg-card p-4">
      <ClusterList />
    </aside>
    <template v-if="cluster">
      <div class="min-w-0 flex-1 p-3">
        <ArrayViewer
          v-if="result" :result="result" :cluster="placed" :compartment="form.compartment" :view-key="form.id" class="h-full"
        />
        <p v-else class="flex h-full items-center justify-center text-sm text-muted-foreground">
          {{ error ? `Cette configuration ne se calcule pas${panels.clusters.right ? " : la raison est à droite." : `. ${error}`}` : "Calcul…" }}
        </p>
      </div>
      <aside v-if="panels.clusters.right" class="flex w-95 shrink-0 flex-col gap-3 overflow-y-auto border-l border-border bg-card p-4">
        <div class="flex items-center justify-between gap-2">
          <p class="truncate text-xs text-muted-foreground">{{ used ? `Dans la salle : ${used}` : "Pas posée dans la salle" }}</p>
          <SaveStatus v-if="!error" :status="project.status.value" class="shrink-0" />
        </div>
        <MountError />
        <GeneralFields />
        <RiggingPanel />
        <Separator />
        <SpeakerChain />
        <FrameExport />
      </aside>
    </template>
    <p v-else class="flex flex-1 items-center justify-center text-sm text-muted-foreground">
      Ce projet n'a pas encore de grappe. Montes-en une, ou reprends celles d'un autre projet.
    </p>
  </div>
</template>
