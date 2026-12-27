<script setup lang="ts">
// Ajouter une source audio : la bibliothèque, réduite à ce qui se pose dans la salle.
import { computed } from "vue";
import { useRouter } from "vue-router";
import LibraryBrowser from "@/components/library/LibraryBrowser.vue";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import type { SingleSource } from "@/lib/sources";
import type { Cluster, Compartment } from "@/lib/types";
import { useProjectContext } from "../context";

const { project, mount, layout } = useProjectContext();
const router = useRouter();
const clusters = computed(() => project.scene.value?.clusters ?? []);
const open = computed({ get: () => layout.adding !== null, set: (v) => !v && (layout.adding = null) });

function add(source: { cluster: Cluster } | { single: SingleSource }, pair: boolean) {
  const at = layout.adding?.at ?? null;
  if ("cluster" in source) {
    project.addArrays(source.cluster, pair, at);
    layout.arrayTab = "place";
  } else project.addSingle(source.single, pair, at);
  open.value = false;
}

/** Une grappe neuve se monte tout de suite : on ouvre ses réglages et ses
 * charges à côté de la salle. */
function create(compartment: Compartment, pair: boolean) {
  project.addArrays(mount.create(compartment), pair, layout.adding?.at ?? null);
  layout.openSettings("mount");
  if (layout.center === "room") layout.center = "both";
  open.value = false;
}
function importOthers() {
  layout.importing = { then: layout.adding };
  layout.adding = null;
}
function editCluster(id: string) {
  mount.chosenId.value = id;
  open.value = false;
  void router.push("/project/clusters");
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="flex h-[min(44rem,88vh)] flex-col gap-0 p-0 sm:max-w-6xl">
      <DialogHeader class="border-b border-border px-5 py-3">
        <DialogTitle>Ajouter une source audio</DialogTitle>
        <DialogDescription class="sr-only">Une grappe du projet, ou une enceinte de la bibliothèque.</DialogDescription>
      </DialogHeader>
      <LibraryBrowser
        adding :clusters="clusters" class="flex-1"
        @add="add" @create="create" @import-clusters="importOthers" @edit-cluster="editCluster"
      />
    </DialogContent>
  </Dialog>
</template>
