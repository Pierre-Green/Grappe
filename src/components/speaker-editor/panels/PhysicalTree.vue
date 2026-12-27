<script setup lang="ts">
// L'objet : ce qu'il occupe et pèse, puis comment il s'accroche.
import { onMounted, onUnmounted, shallowRef } from "vue";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";
import { formatKg } from "@/lib/format";
import { useSpeakerEditor } from "../context";
import { plural } from "../labels";
import LayerRow from "./LayerRow.vue";

const { document: doc } = useSpeakerEditor();
const { data, view, selection, layers } = doc;
/** Enceintes dont on peut reprendre le modèle 3D, comme deux versions d'une même caisse. */
const donors = shallowRef<[string, string][]>([]);
const findDonors = async () => (donors.value = (await doc.attempt(() => api.listSpeakerMeshes(doc.speakerId))) ?? []);
// L'autre enceinte s'édite dans une autre fenêtre : on revoit la liste en revenant.
onMounted(() => {
  void findDonors();
  window.addEventListener("focus", findDonors);
});
onUnmounted(() => window.removeEventListener("focus", findDonors));
</script>

<template>
  <div v-if="data && view" class="flex flex-col gap-5">
    <section class="flex flex-col gap-0.5">
      <h2 class="mb-1 px-2 text-sm font-semibold">Encombrement</h2>
      <LayerRow
        v-model:shown="layers.body" name="Caisse" :hint="formatKg(view.massKg)"
        :selected="selection.kind === 'sheet'" @select="selection = { kind: 'sheet' }"
      />
      <LayerRow v-if="view.centreOfGravityMm" v-model:shown="layers.centreOfGravity" name="Centre de gravité" @select="selection = { kind: 'sheet' }" />
      <LayerRow
        v-if="data.mesh" v-model:shown="layers.mesh" name="Modèle 3D" :hint="data.mesh.file.split('.').pop()!.toUpperCase()"
        :selected="selection.kind === 'mesh'" @select="selection = { kind: 'mesh' }"
      />
      <div v-else class="mx-2 mt-1 flex flex-col items-start gap-1.5">
        <Button size="xs" variant="outline" @click="doc.importMesh">+ Modèle 3D</Button>
        <Button v-for="[id, name] in donors" :key="id" size="xs" variant="outline" class="max-w-full" @click="doc.copyMesh(id)">
          <span class="truncate">Reprendre celui de {{ name }}</span>
        </Button>
      </div>
    </section>

    <section v-if="view.rigging.length > 0 || doc.speaker.value" class="flex flex-col gap-0.5">
      <h2 class="mb-1 px-2 text-sm font-semibold">Accroche</h2>
      <LayerRow
        v-if="view.rigging.length > 0" v-model:shown="layers.rigging" name="Accastillage"
        :hint="plural(view.rigging.length, 'point')" :selected="selection.kind === 'hardware' || selection.kind === 'rigging'"
        :warning="!!doc.report.value?.problem" @select="selection = { kind: 'hardware' }"
      />
      <LayerRow v-if="doc.speaker.value" name="Compatibilités" :selected="selection.kind === 'fit'" @select="selection = { kind: 'fit' }" />
    </section>
  </div>
</template>
