<script setup lang="ts">
// Les montages du projet, posés dans la salle ou non, et l'export d'audit.
import { computed, ref } from "vue";
import { useRouter } from "vue-router";
import GroupedList from "@/components/common/GroupedList.vue";
import { useAuditExport } from "@/components/cluster-editor/composables/useAuditExport";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Input } from "@/components/ui/input";
import { useSourceCatalog } from "@/composables/useSourceCatalog";
import { confirmDelete, type MenuItem } from "@/lib/menu";
import { useProjectContext } from "../context";
import EquipmentUpdates from "../panels/EquipmentUpdates.vue";

const { project, mount, layout } = useProjectContext();
const { groupClusters, composition } = useSourceCatalog();
const router = useRouter();
const clusters = computed(() => project.scene.value?.clusters ?? []);
const shownId = computed(() => mount.cluster.value?.id ?? null);
const audit = useAuditExport({ clusters, currentId: () => shownId.value });
const { selection, scope, exporting, message } = audit;

const search = ref("");
const groups = computed(() => {
  const words = search.value.toLowerCase().split(/\s+/).filter(Boolean);
  return groupClusters(clusters.value).map((g) => ({
    label: g.plural,
    items: g.clusters
      .map((c) => ({ id: c.id, name: c.name, hint: composition(c) }))
      .filter((c) => words.every((w) => `${c.name} ${c.hint}`.toLowerCase().includes(w))),
  }));
});

function place(id: string) {
  const cluster = clusters.value.find((c) => c.id === id);
  if (!cluster) return;
  project.addArrays(cluster, true, null);
  layout.arrayTab = "place";
  void router.push("/project");
}

function menu(id: string): MenuItem[] {
  const placed = project.placedWith(id).map((a) => a.name);
  return [
    { label: "Poser dans la salle, gauche et droite", run: () => place(id) },
    { label: "Dupliquer", run: () => mount.duplicate(id) },
    confirmDelete(() => project.removeCluster(id), placed.length > 0 ? `Retire aussi de la salle : ${placed.join(", ")}` : null),
  ];
}
</script>

<template>
  <div class="flex flex-col gap-3">
    <div class="flex gap-1.5">
      <Button size="sm" variant="outline" class="flex-1" @click="mount.create('flown')">+ Grappe</Button>
      <Button size="sm" variant="outline" class="flex-1" @click="mount.create('stacked')">+ Stack</Button>
    </div>
    <Button size="sm" variant="outline" @click="layout.importing = { then: null }">Reprendre d'un autre projet…</Button>
    <EquipmentUpdates />
    <template v-if="clusters.length > 0">
      <Input v-model="search" type="search" placeholder="Chercher" aria-label="Chercher une grappe" />
      <GroupedList :groups="groups" :selected="shownId" :menu="menu" class="-mx-2" @select="mount.chosenId.value = $event">
        <template #before="{ item }">
          <Checkbox
            :model-value="selection.has(item.id)" :aria-label="`Cocher ${item.name} pour l'export d'audit`"
            @update:model-value="audit.toggle(item.id)"
          />
        </template>
      </GroupedList>
      <div class="flex flex-col gap-1.5">
        <Button size="sm" variant="outline" :disabled="exporting" @click="audit.run">
          {{ exporting ? "Export en cours…" : "Exporter pour audit" }}
        </Button>
        <p class="flex items-center text-xs text-muted-foreground">
          Portée : {{ scope.label }}
          <InfoTip
            text="JSON autoportant : d'abord les définitions des enceintes, bumpers et barres utilisés, puis chaque grappe avec le détail de ses jonctions — positions, efforts, moments de barre, efforts sur chaque goupille et taux de travail des cinq chemins. Sans coche, seule la grappe affichée est exportée."
          />
          <button class="ml-auto text-primary hover:underline" @click="audit.toggleAll">
            {{ selection.size < clusters.length ? "Tout cocher" : "Tout décocher" }}
          </button>
        </p>
        <p v-if="message" class="text-xs break-all" :class="message.failed ? 'text-destructive' : 'text-status-ok'">{{ message.text }}</p>
      </div>
    </template>
  </div>
</template>
