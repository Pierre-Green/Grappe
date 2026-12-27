<script setup lang="ts">
// Reprendre des grappes d'un autre projet. Ce sont des copies : les deux projets
// restent indépendants.
import { computed, ref, shallowRef, watch } from "vue";
import GroupedList from "@/components/common/GroupedList.vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { useSourceCatalog } from "@/composables/useSourceCatalog";
import { api } from "@/lib/api";
import { plain } from "@/lib/objects";
import type { Cluster, Equipment } from "@/lib/types";
import { fileName } from "../composables/useProject";
import { useProjectContext } from "../context";

const { project, mount, layout } = useProjectContext();
const { groupClusters, composition } = useSourceCatalog();

const open = computed({ get: () => layout.importing !== null, set: (v) => !v && close() });
function close() {
  layout.adding = layout.importing?.then ?? null;
  layout.importing = null;
}

/** Projet choisi : le chemin d'un fichier, ou l'identifiant d'un brouillon. */
const from = ref<string | null>(null);
/** Fichier choisi ici, s'il n'était pas dans les récents. */
const other = ref<string | null>(null);
const clusters = ref<Cluster[]>([]);
/** Leur matériel : elles arrivent avec, et gardent leurs charges. */
const equipment = shallowRef<Equipment | null>(null);
const checked = ref(new Set<string>());
const search = ref("");
const error = ref<string | null>(null);

const drafts = computed(() =>
  project.drafts.value.filter((s) => s.clusters.length > 0 && (project.path.value || s.id !== project.scene.value?.id)),
);
const sources = computed(() => {
  const files = [...new Set([...(other.value ? [other.value] : []), ...project.recentFiles.value])];
  return [
    { label: "Fichiers", items: files.filter((p) => p !== project.path.value).map((p) => ({ id: p, name: fileName(p) })) },
    { label: "Projets sans fichier", items: drafts.value.map((s) => ({ id: s.id, name: s.name })) },
  ];
});
const groups = computed(() => {
  const words = search.value.toLowerCase().split(/\s+/).filter(Boolean);
  return groupClusters(clusters.value).map((g) => ({
    label: g.plural,
    items: g.clusters
      .map((c) => ({ id: c.id, name: c.name, hint: composition(c, equipment.value?.speakers) }))
      .filter((c) => words.every((w) => `${c.name} ${c.hint}`.toLowerCase().includes(w))),
  }));
});

async function read(id: string) {
  from.value = id;
  clusters.value = [];
  checked.value = new Set();
  error.value = null;
  try {
    const found = drafts.value.find((s) => s.id === id) ?? await api.openProjectFile(id);
    if (from.value === id) [clusters.value, equipment.value] = [found.clusters, found.equipment];
  } catch (e) {
    if (from.value === id) error.value = String(e);
  }
}
async function pick() {
  try {
    const file = await api.pickProject();
    if (!file) return;
    other.value = file;
    await read(file);
  } catch (e) {
    error.value = String(e);
  }
}
function toggle(id: string) {
  const next = new Set(checked.value);
  if (!next.delete(id)) next.add(id);
  checked.value = next;
}

watch(open, (now) => {
  if (!now) return;
  search.value = "";
  other.value = null;
  from.value = null;
  clusters.value = [];
  checked.value = new Set();
  error.value = null;
  const first = sources.value.flatMap((g) => g.items)[0];
  if (first) void read(first.id);
});

/** Un projet n'a qu'une version de chaque pièce : la sienne reste. */
const clashes = computed(() => {
  const [mine, theirs] = [project.equipment.value, equipment.value];
  if (!theirs) return [];
  const chosen = clusters.value.filter((c) => checked.value.has(c.id));
  const used = new Set(chosen.flatMap((c) => [...c.speakerModelIds, c.bumperModelId]));
  const own = [...mine.speakers, ...mine.bumpers];
  return [...theirs.speakers, ...theirs.bumpers]
    .filter((p) => used.has(p.id) && own.some((o) => o.id === p.id && JSON.stringify(o) !== JSON.stringify(p)))
    .map((p) => p.name);
});

function add() {
  const copies = clusters.value
    .filter((c) => checked.value.has(c.id))
    .map((c) => ({ ...plain(c), id: crypto.randomUUID() }));
  project.addClusters(copies, equipment.value ?? undefined);
  mount.chosenId.value = copies[0]?.id ?? null;
  close();
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-3xl">
      <DialogHeader>
        <DialogTitle>Reprendre des grappes d'un autre projet</DialogTitle>
        <DialogDescription>Ce sont des copies : les modifier ici ne change pas l'autre projet.</DialogDescription>
      </DialogHeader>
      <div class="grid h-[26rem] grid-cols-[14rem_1fr] gap-4">
        <div class="flex min-h-0 flex-col gap-3 border-r border-border pr-3">
          <Button size="sm" variant="outline" @click="pick">Choisir un fichier…</Button>
          <GroupedList :groups="sources" :selected="from" class="min-h-0 flex-1 overflow-y-auto" @select="read" />
        </div>
        <div class="flex min-h-0 flex-col gap-3">
          <Input v-model="search" type="search" placeholder="Chercher : 12u, 60m, CCA…" aria-label="Chercher une grappe" />
          <p v-if="error" role="alert" class="text-xs text-destructive">{{ error }}</p>
          <p v-else-if="clusters.length === 0" class="px-2 text-xs text-muted-foreground">
            {{ from ? "Ce projet n'a pas de grappe." : "Choisis le fichier d'un autre projet." }}
          </p>
          <GroupedList :groups="groups" :selected="null" class="min-h-0 flex-1 overflow-y-auto" @select="toggle">
            <template #before="{ item }">
              <Checkbox :model-value="checked.has(item.id)" :aria-label="`Reprendre ${item.name}`" @update:model-value="toggle(item.id)" />
            </template>
          </GroupedList>
        </div>
      </div>
      <p v-if="clashes.length > 0" class="text-xs text-status-warn">
        Ce projet a déjà une autre version de {{ clashes.join(", ") }}. Les grappes reprises l'utiliseront : leurs charges peuvent changer.
      </p>
      <div class="flex justify-end gap-2">
        <Button variant="outline" @click="close">Annuler</Button>
        <Button :disabled="checked.size === 0" @click="add">Reprendre{{ checked.size > 0 ? ` (${checked.size})` : "" }}</Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
