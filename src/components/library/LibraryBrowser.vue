<script setup lang="ts">
// Le navigateur de la bibliothèque : les marques à gauche, les types de pièces au-dessus, la liste, puis l'aperçu et
// ses actions. Le même partout. Pour ajouter une source à un projet (`adding`), il ne
// montre que ce qui s'y pose, grappes du projet comprises.
import { computed, onMounted, ref, watch } from "vue";
import GroupedList, { type ListGroup } from "@/components/common/GroupedList.vue";
import SourcePreview from "@/components/sources/SourcePreview.vue";
import SourceThumbnail from "@/components/sources/SourceThumbnail.vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { useSourceCatalog } from "@/composables/useSourceCatalog";
import { api } from "@/lib/api";
import type { MenuItem } from "@/lib/menu";
import type { SingleSource } from "@/lib/sources";
import type { Cluster, Compartment, GllContent, GllWanted, PartKey } from "@/lib/types";
import { useOnline, useOnlineSync } from "@/composables/useOnline";
import GllDialog from "@/components/common/GllDialog.vue";
import ImportPartsDialog from "./ImportPartsDialog.vue";
import NewPartDialog from "./NewPartDialog.vue";
import OnlineDialog from "./OnlineDialog.vue";
import SendPartsDialog from "./SendPartsDialog.vue";
import { useParts, type Part } from "./useParts";

const props = defineProps<{ adding?: boolean; clusters?: Cluster[] }>();
const emit = defineEmits<{
  add: [source: { cluster: Cluster } | { single: SingleSource }, pair: boolean];
  create: [compartment: Compartment, pair: boolean];
  importClusters: [];
  editCluster: [id: string];
}>();

const ALL = "all";
const library = useParts();
const { sources, rigging, sending, importing, gll, failure, notice } = library;
const { groupClusters, composition } = useSourceCatalog();
const search = ref("");
const creating = ref(false);
const online = ref(false);
/** Ouvrir la fenêtre sur ce qui a changé. */
const updates = ref(false);
function showOnline(late = false) {
  updates.value = late;
  online.value = true;
}
const { outdated, refresh } = useOnline();
useOnlineSync();
const loaded = ref(false);
/** Rien à monter ni à poser : Grappe ne livre aucune enceinte. */
const empty = computed(() => [...sources.value, ...rigging.value].every((g) => g.parts.length === 0) && !props.clusters?.length);

type Entry = { key: string; name: string; hint: string; words: string } & ({ cluster: Cluster; part?: undefined } | { part: Part; cluster?: undefined });
interface Family { id: string; label: string; entries: Entry[]; empty: string }

const clusterFamilies = computed<Family[]>(() =>
  groupClusters(props.clusters ?? []).map((g) => ({
    id: g.compartment, label: g.plural, empty: "Aucune dans ce projet pour l'instant.",
    entries: g.clusters.map((cluster) => {
      const hint = composition(cluster);
      return { key: `cluster:${cluster.id}`, name: cluster.name, hint, words: `${g.plural} ${cluster.name} ${hint}`, cluster };
    }),
  })),
);
const partFamily = (g: { id: string; label: string; parts: Part[] }): Family => ({
  id: g.id, label: g.label, empty: "",
  entries: g.parts.map((part) => ({
    key: `${part.kind}:${part.id}`, name: part.name, hint: `${part.facts} · ${library.origin(part)}`,
    words: [g.label, part.brand, part.name, ...part.tags].join(" "), part,
  })),
});
const NO_BRAND = "Sans marque";
interface Shelf { id: string; label: string; families: Family[] }
/** Les marques d'abord, dans l'ordre alphabétique, et leurs types de pièces dessous. Ce qui
 * n'a pas de marque ferme la marche. */
const brands = computed<Shelf[]>(() => {
  const all = [...sources.value, ...(props.adding ? [] : rigging.value)];
  const names = [...new Set(all.flatMap((g) => g.parts).map((p) => p.brand))];
  names.sort((a, b) => Number(!a) - Number(!b) || a.localeCompare(b, "fr"));
  return names.map((name) => {
    const id = `brand:${name}`;
    const families = all.map((g) => partFamily({ ...g, parts: g.parts.filter((p) => p.brand === name) }));
    return { id, label: name || NO_BRAND, families: families.filter((f) => f.entries.length > 0) };
  });
});
const shelves = computed<Shelf[]>(() => [
  ...(props.adding ? [{ id: "clusters", label: "Grappes du projet", families: clusterFamilies.value }] : []),
  ...brands.value,
]);
const count = (families: Family[]) => families.reduce((n, f) => n + f.entries.length, 0);

const brand = ref(ALL);
const kind = ref(ALL);
/** Une marque renommée ou vidée n'existe plus : on revient à tout. */
const shelf = computed(() => shelves.value.find((s) => s.id === brand.value));
const words = computed(() => search.value.toLowerCase().split(/\s+/).filter(Boolean));
const searching = computed(() => words.value.length > 0);
// Chercher parcourt toutes les marques et tous les types ; un type choisi ensuite resserre.
watch(searching, () => (kind.value = ALL));

/** Ce que la marque ou la recherche retient, tous types confondus. */
const scope = computed<Shelf[]>(() => {
  if (!searching.value) return shelf.value ? [shelf.value] : shelves.value;
  const found = (e: Entry) => words.value.every((w) => e.words.toLowerCase().includes(w));
  return shelves.value.map((s) => ({ ...s, families: s.families.map((f) => ({ ...f, entries: f.entries.filter(found) })) }));
});
/** Les types présents, dans leur ordre habituel. */
const kinds = computed(() => {
  const all = scope.value.flatMap((s) => s.families);
  const order = [...clusterFamilies.value, ...sources.value, ...rigging.value];
  return order.map(({ id, label }) => ({ id, label, count: count(all.filter((f) => f.id === id)) })).filter((k) => k.count > 0);
});
/** Une marque n'a pas tous les types. */
const type = computed(() => (kinds.value.some((k) => k.id === kind.value) ? kind.value : ALL));
const shown = computed<Shelf[]>(() =>
  scope.value.map((s) => ({ ...s, families: s.families.filter((f) => type.value === ALL || f.id === type.value) })),
);
const entries = computed(() => shown.value.flatMap((s) => s.families).flatMap((f) => f.entries));
const groups = computed<ListGroup[]>(() =>
  shown.value.flatMap((s) =>
    s.families.map((f) => ({
      title: s.label,
      label: f.label,
      items: f.entries.map((e) => ({ id: e.key, name: e.name, hint: e.hint })),
      empty: searching.value || !shelf.value ? undefined : f.empty,
    })),
  ),
);

const selectedKey = ref<string | null>(null);
// La première est choisie d'office : l'aperçu n'est jamais vide.
const selected = computed(() => entries.value.find((e) => e.key === selectedKey.value) ?? entries.value[0]);
const part = computed(() => selected.value?.part);
function targetOf(e: Entry) {
  if (e.cluster) return { cluster: e.cluster };
  const { source, bumper, bar } = e.part;
  return source ? { single: source } : bumper ? { bumper } : { bar: bar! };
}
const previewed = computed(() => (selected.value ? targetOf(selected.value) : null));
const targets = computed(() => new Map(entries.value.map((e) => [e.key, targetOf(e)])));

const list = ref<HTMLElement>();
watch([brand, type, search], () => list.value?.scrollTo({ top: 0 }));
function show(id: string) {
  brand.value = id;
  search.value = "";
}
function showAll() {
  show(ALL);
  kind.value = ALL;
}

// --- Ajouter au projet -----------------------------------------------------------
// Une grappe va presque toujours par deux, une enceinte seule rarement.
const pair = ref(true);
watch(() => !!selected.value?.cluster, (cluster) => (pair.value = cluster), { immediate: true });
function add() {
  const e = selected.value;
  if (e?.cluster) emit("add", { cluster: e.cluster }, pair.value);
  else if (e?.part?.source) emit("add", { single: e.part.source }, pair.value);
}

function edit() {
  if (selected.value?.cluster) emit("editCluster", selected.value.cluster.id);
  else if (part.value) void library.open(part.value);
}
function activate(key: string) {
  selectedKey.value = key;
  if (props.adding) add();
  else edit();
}
function menu(key: string): MenuItem[] {
  const e = entries.value.find((x) => x.key === key);
  if (e?.cluster) return [{ label: "Modifier le montage", run: () => emit("editCluster", e.cluster.id) }];
  return e?.part ? library.menu(e.part) : [];
}
async function takeGll(content: GllContent, wanted: GllWanted[], bumpers: GllWanted[]) {
  await api.importGllCabinets(content.ticket, wanted, bumpers);
  await library.imported([...wanted, ...bumpers].filter((w) => w.action !== "keep").length);
  showAll();
  // Une boîte de grappe ou une enceinte posée : c'est l'import qui le dit.
  selectedKey.value = entries.value.find((e) => e.part?.id === wanted[0].id)?.key ?? null;
}
function created(p: PartKey) {
  showAll();
  selectedKey.value = `${p.kind}:${p.id}`;
  void library.open(p);
}

onMounted(async () => {
  // Ne retient rien : hors connexion, seule la liste en ligne manque.
  void refresh();
  await library.load();
  loaded.value = true;
});
defineExpose({ pick: library.pick, showOnline, receive: (path: string) => (importing.value = { path }) });
</script>

<template>
  <div class="grid min-h-0 grid-cols-[13rem_1fr_20rem]">
    <nav class="flex min-h-0 flex-col gap-0.5 overflow-y-auto border-r border-border p-3 text-sm" aria-label="Marques">
      <template v-for="s in [{ id: ALL, label: adding ? 'Toutes les sources' : 'Toutes les marques', families: shelves.flatMap((x) => x.families) }, ...shelves]" :key="s.id">
        <button
          class="flex shrink-0 items-center justify-between gap-2 rounded-md px-2.5 py-2 text-left hover:bg-accent"
          :class="(shelf?.id ?? ALL) === s.id && !searching ? 'bg-accent font-medium text-accent-foreground' : ''" :aria-pressed="(shelf?.id ?? ALL) === s.id && !searching" @click="show(s.id)"
        >
          <span class="truncate" :title="s.label">{{ s.label }}</span><span class="text-xs font-normal text-muted-foreground tabular-nums">{{ count(s.families) }}</span>
        </button>
        <hr v-if="s.id === ALL || s.id === 'clusters'" class="my-2 border-border" />
      </template>
    </nav>

    <div class="flex min-h-0 min-w-0 flex-col gap-3 p-3">
      <div class="flex gap-2">
        <Input v-model="search" type="search" :placeholder="adding ? 'Chercher partout : 12u, 60m, CCA…' : 'Chercher une pièce'" aria-label="Chercher dans la bibliothèque" class="flex-1" />
        <Button variant="outline" title="Des pièces (.grain) ou un GLL d'EASE" @click="library.pick">Importer…</Button>
        <Button variant="outline" title="Les GLL des constructeurs et les graines, en ligne" @click="showOnline()">
          Télécharger…<span v-if="outdated.length > 0" class="rounded-full bg-primary px-1.5 text-xs text-primary-foreground tabular-nums" :title="`${outdated.length} à mettre à jour`">{{ outdated.length }}</span>
        </Button>
        <Button variant="outline" @click="creating = true">Nouvelle pièce</Button>
      </div>
      <div v-if="kinds.length > 0" class="flex flex-wrap gap-1.5" role="group" aria-label="Types de pièces">
        <button
          v-for="k in [{ id: ALL, label: 'Tout', count: count(scope.flatMap((s) => s.families)) }, ...kinds]" :key="k.id" type="button"
          class="flex items-center gap-1.5 rounded-full border px-3 py-1 text-sm focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
          :class="type === k.id ? 'border-primary bg-primary font-medium text-primary-foreground' : 'border-border bg-card hover:bg-accent'" :aria-pressed="type === k.id" @click="kind = k.id"
        >
          {{ k.label }}<span class="text-xs font-normal tabular-nums opacity-70">{{ k.count }}</span>
        </button>
      </div>
      <p v-if="failure" role="alert" class="px-2 text-xs wrap-anywhere text-destructive">{{ failure }}</p>
      <p v-else-if="notice" role="status" class="px-2 text-xs wrap-anywhere text-muted-foreground">{{ notice }}</p>
      <div ref="list" class="min-h-0 flex-1 overflow-y-auto">
        <GroupedList :groups="groups" :selected="selected?.key ?? null" :menu="menu" @select="selectedKey = $event" @open="activate">
          <template #before="{ item }">
            <SourceThumbnail :target="targets.get(item.id)!" @click="selectedKey = item.id" @dblclick="activate(item.id)" />
          </template>
        </GroupedList>
        <div v-if="loaded && empty" class="flex flex-col items-center gap-3 px-6 py-12 text-center text-sm text-muted-foreground">
          <p>Ta bibliothèque est vide. Télécharge des enceintes, importe un fichier, ou pars d'une nouvelle pièce.</p>
          <Button @click="showOnline()">Télécharger des pièces</Button>
        </div>
        <p v-else-if="loaded && entries.length === 0 && (searching || !shelf)" class="px-2 py-4 text-xs text-muted-foreground">Rien ne correspond.</p>
      </div>
      <div v-if="adding && !search" class="flex flex-wrap items-center gap-2">
        <Button v-if="type !== 'stacked'" size="sm" variant="outline" @click="emit('create', 'flown', true)">Monter une grappe</Button>
        <Button v-if="type !== 'flown'" size="sm" variant="outline" @click="emit('create', 'stacked', true)">Monter un stack</Button>
        <Button size="sm" variant="ghost" @click="emit('importClusters')">Reprendre d'un autre projet…</Button>
      </div>
    </div>

    <div class="flex min-h-0 flex-col gap-3 border-l border-border p-3">
      <SourcePreview :target="previewed" class="flex-1 overflow-y-auto" />
      <template v-if="selected">
        <p v-if="adding && part && !library.inLibrary(part)" class="text-xs text-muted-foreground">Cette enceinte n'existe que dans ce projet : importe-la dans la bibliothèque pour la modifier.</p>
        <p v-else-if="adding && part && library.copied(part)" class="text-xs text-muted-foreground">Le projet garde sa copie : si tu modifies la fiche, il te proposera la mise à jour.</p>
        <label v-if="adding" class="flex items-center gap-2 text-xs"><Checkbox v-model="pair" />Gauche et droite</label>
        <div class="flex justify-end gap-2">
          <Button v-if="!adding && part" variant="outline" @click="library.duplicate(part)">Dupliquer</Button>
          <Button v-if="selected.cluster || (part && library.inLibrary(part))" :variant="adding ? 'outline' : 'default'" @click="edit">
            {{ selected.cluster ? "Modifier le montage" : "Ouvrir l'éditeur" }}
          </Button>
          <Button v-if="adding" @click="add">Ajouter</Button>
        </div>
      </template>
    </div>

    <NewPartDialog v-model:open="creating" @created="created" />
    <SendPartsDialog :part="sending" :others="library.others.value" :bar="library.bar.value?.name" @close="sending = null" @sent="library.sent" />
    <OnlineDialog v-model:open="online" :updates="updates" @gll="gll = $event" @grain="importing = $event" />
    <GllDialog v-model:content="gll" several :take="takeGll" />
    <ImportPartsDialog v-model:file="importing" @imported="library.imported" />
  </div>
</template>
