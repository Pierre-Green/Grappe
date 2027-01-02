<script setup lang="ts">
// Ce qui se télécharge, GLL des constructeurs et graines ensemble, rangé comme la bibliothèque : les
// marques à gauche, la provenance et les types au-dessus, puis ce que contient le fichier choisi.
// Le télécharger mène ensuite au même endroit qu'un fichier de l'ordinateur (`GllDialog` ou
// `ImportPartsDialog`).
import { computed, onScopeDispose, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import GroupedList, { type ListGroup } from "@/components/common/GroupedList.vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { useOnline } from "@/composables/useOnline";
import { api } from "@/lib/api";
import { formatMegabytes } from "@/lib/format";
import { SOURCE_KINDS } from "@/lib/sources";
import type { GllContent, OnlineBrand, OnlineFile, OnlineSource, ReceivedGrain } from "@/lib/types";
import OnlineDetails from "./OnlineDetails.vue";
import OnlineSourceBadge from "./OnlineSourceBadge.vue";
import { SOURCES } from "./onlineSources";

const open = defineModel<boolean>("open", { required: true });
/** `updates` : s'ouvre sur ce qui a changé. */
const props = defineProps<{ updates?: boolean }>();
const emit = defineEmits<{ gll: [content: GllContent]; grain: [grain: ReceivedGrain] }>();

const { brands, loading, error, refresh } = useOnline();

interface Entry { key: string; brand: OnlineBrand; file: OnlineFile; kind: string; words: string; hint: string }
/** Un bumper seul, par exemple. */
const OTHER = { kind: "other", plural: "Autres" };
const KINDS = [...SOURCE_KINDS, OTHER];
const count = (n: number, one: string) => `${n} ${one}${n > 1 ? "s" : ""}`;

/** Les modèles se cherchent aussi : « V12 » trouve la V-Series. Pas le nom du fichier, où ce
 * serait un numéro de version. */
const all = computed<Entry[]>(() =>
  brands.value.flatMap((brand) =>
    brand.files.map((file) => {
      const names = file.models.map((m) => m.name);
      // Rangés par type : le premier modèle donne celui du fichier.
      const kind = file.models[0]?.kind ?? OTHER.kind;
      const label = KINDS.find((k) => k.kind === kind)!.plural;
      const content = names.length > 1 ? names.join(", ") : file.models[0]?.sizeMm ? `${file.models[0].sizeMm.join(" × ")} mm` : "";
      return {
        key: `${file.source}/${brand.id}/${file.id}`, brand, file, kind,
        words: [brand.name, file.name, label, SOURCES[file.source].label, ...names].join(" ").toLowerCase(),
        hint: [content, formatMegabytes(file.bytes)].filter(Boolean).join(" · "),
      };
    }).sort((a, b) => a.file.name.localeCompare(b.file.name, "fr", { numeric: true })),
  ),
);

const ALL = "all";
const shelf = ref(ALL);
const kind = ref(ALL);
/** Seulement les GLL, seulement les graines, ou tout. */
const source = ref<OnlineSource | typeof ALL>(ALL);
const search = ref("");
const words = computed(() => search.value.toLowerCase().split(/\s+/).filter(Boolean));
const searching = computed(() => words.value.length > 0);
// Chercher parcourt toutes les marques et tous les types ; un type choisi ensuite resserre.
watch(searching, () => (kind.value = ALL));

/** Ce qui a changé et ce qu'on a déjà, puis les marques. */
const shelves = computed(() => {
  const status = (id: OnlineFile["status"], label: string) => ({ id: id as string, label, entries: all.value.filter((e) => e.file.status === id) });
  const own = [status("outdated", "À mettre à jour"), status("imported", "Déjà importés")].filter((s) => s.entries.length > 0);
  return {
    own: [{ id: ALL, label: "Toutes les marques", entries: all.value }, ...own],
    brands: brands.value.map((b) => ({ id: `brand:${b.id}`, label: b.name, entries: all.value.filter((e) => e.brand === b) })),
  };
});
/** Une liste vidée n'existe plus : on revient à tout. */
const current = computed(() => [...shelves.value.own, ...shelves.value.brands].find((s) => s.id === shelf.value) ?? shelves.value.own[0]);
const found = computed(() => (searching.value ? all.value.filter((e) => words.value.every((w) => e.words.includes(w))) : current.value.entries));
const ofSource = (s: OnlineSource) => found.value.filter((e) => e.file.source === s);
/** Ce qu'une marque propose de la provenance choisie. */
const offered = (entries: Entry[]) => entries.filter((e) => source.value === ALL || e.file.source === source.value).length;
const origins = computed(() => [
  { id: ALL as OnlineSource | typeof ALL, label: "Tout", count: found.value.length },
  ...(["gll", "grain"] as const).map((s) => ({ id: s, label: SOURCES[s].plural, count: ofSource(s).length })),
]);
const scope = computed(() => (source.value === ALL ? found.value : ofSource(source.value)));
const kinds = computed(() => KINDS.map((k) => ({ id: k.kind as string, label: k.plural, count: scope.value.filter((e) => e.kind === k.kind).length })).filter((k) => k.count > 0));
const type = computed(() => (kinds.value.some((k) => k.id === kind.value) ? kind.value : ALL));
const entries = computed(() =>
  brands.value.flatMap((b) => kinds.value.flatMap((k) => scope.value.filter((e) => e.brand === b && e.kind === k.id && (type.value === ALL || type.value === k.id)))),
);
const byKey = computed(() => new Map(entries.value.map((e) => [e.key, e])));
const groups = computed<ListGroup[]>(() =>
  brands.value.flatMap((b) =>
    kinds.value.map((k) => ({
      title: b.name, label: k.label,
      items: entries.value.filter((e) => e.brand === b && e.kind === k.id).map((e) => ({ id: e.key, name: e.file.name, hint: e.hint })),
    })),
  ),
);

const selectedKey = ref<string | null>(null);
// Le premier est choisi d'office : la fiche n'est jamais vide.
const selected = computed(() => byKey.value.get(selectedKey.value ?? "") ?? entries.value[0]);
const facts = computed(() => {
  const { brand, file } = selected.value!;
  return [`${brand.name}, version ${file.version}`, [formatMegabytes(file.bytes), file.bumpers > 0 && count(file.bumpers, "bumper"), file.bars > 0 && (file.bars > 1 ? `${file.bars} barres de déport` : "1 barre de déport")].filter(Boolean).join(", "), file.file];
});

const list = ref<HTMLElement>();
watch([shelf, source, type, search], () => list.value?.scrollTo({ top: 0 }));
function show(id: string) {
  shelf.value = id;
  search.value = "";
}

watch(open, (now) => {
  if (!now) return;
  // La liste peut n'être pas encore lue ; sans rien à mettre à jour, `current` montre tout.
  show(props.updates ? "outdated" : ALL);
  [source.value, kind.value, failure.value] = [ALL, ALL, null];
  void refresh(true);
});

// --- Télécharger ------------------------------------------------------------------
const STATUS = { new: "", imported: "Déjà importé", outdated: "Nouvelle version" };
const ACTIONS = { new: "Télécharger", imported: "Télécharger à nouveau", outdated: "Mettre à jour" };
const failure = ref<string | null>(null);
const fetching = ref<string | null>(null);
const progress = ref(0);
const heard = listen<number>("online-progress", ({ payload }) => (progress.value = payload));
onScopeDispose(() => void heard.then((stop) => stop()));
const percent = computed(() => (progress.value < 1 ? `${Math.round(progress.value * 100)} %` : "Lecture…"));

watch(() => selected.value?.key, () => (failure.value = null));

async function take(key: string) {
  const entry = byKey.value.get(key);
  if (!entry || fetching.value) return;
  selectedKey.value = key;
  [failure.value, progress.value, fetching.value] = [null, 0, key];
  try {
    if (entry.file.source === "grain") {
      const grain = await api.openOnlineGrain(entry.brand.id, entry.file.id);
      if (!open.value) return;
      open.value = false;
      return emit("grain", grain);
    }
    const content = await api.openOnlineGll(entry.brand.id, entry.file.id);
    // Fermée pendant le téléchargement : on n'en veut plus.
    if (!open.value) return void api.closeGll(content.ticket);
    open.value = false;
    emit("gll", content);
  } catch (e) {
    failure.value = String(e);
  } finally {
    fetching.value = null;
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="flex h-[min(46rem,calc(100vh-3rem))] flex-col gap-3 sm:max-w-6xl">
      <DialogHeader>
        <DialogTitle>Télécharger des pièces</DialogTitle>
        <DialogDescription>Les GLL des constructeurs et les graines fournis avec cette version de Grappe. Tu choisis ensuite quoi en importer.</DialogDescription>
      </DialogHeader>
      <div v-if="error" class="flex items-center gap-3 rounded-lg border border-border p-3 text-sm">
        <p role="alert" class="min-w-0 flex-1 wrap-anywhere">La liste ne se charge pas : {{ error }}. Le reste de Grappe marche sans.</p>
        <Button size="sm" variant="outline" :disabled="loading" @click="refresh(true)">Réessayer</Button>
      </div>
      <p v-else-if="loading && brands.length === 0" role="status" class="py-6 text-center text-sm text-muted-foreground">Lecture de la liste…</p>
      <p v-else-if="brands.length === 0" class="py-6 text-center text-sm text-muted-foreground">
        Rien n'est encore proposé avec cette version. Tu peux toujours importer un fichier de ton ordinateur.
      </p>

      <div v-if="brands.length > 0" class="-mx-4 -mb-4 grid min-h-0 flex-1 grid-cols-[11rem_minmax(0,1fr)_17rem] border-t border-border lg:grid-cols-[13rem_minmax(0,1fr)_21rem]">
        <nav class="flex min-h-0 flex-col gap-0.5 overflow-y-auto border-r border-border p-3 text-sm" aria-label="Marques en ligne">
          <template v-for="(part, i) in [shelves.own, shelves.brands]" :key="i">
            <hr v-if="i > 0" class="my-2 border-border" />
            <button
              v-for="s in part" :key="s.id" type="button" class="flex shrink-0 items-center justify-between gap-2 rounded-md px-2.5 py-2 text-left hover:bg-accent"
              :class="current.id === s.id && !searching ? 'bg-accent font-medium text-accent-foreground' : ''" :aria-pressed="current.id === s.id && !searching" @click="show(s.id)"
            >
              <span class="truncate" :title="s.label">{{ s.label }}</span>
              <span class="text-xs font-normal tabular-nums" :class="s.id === 'outdated' ? 'rounded-full bg-primary px-1.5 text-primary-foreground' : 'text-muted-foreground'">{{ offered(s.entries) }}</span>
            </button>
          </template>
        </nav>

        <div class="flex min-h-0 min-w-0 flex-col gap-3 p-3">
          <div class="flex gap-2">
            <Input v-model="search" type="search" placeholder="Chercher partout : K2, V12, sub…" aria-label="Chercher dans ce qui se télécharge" class="min-w-0 flex-1" />
            <div class="flex shrink-0 rounded-md border border-border p-0.5 text-sm" role="group" aria-label="Provenance">
              <button
                v-for="o in origins" :key="o.id" type="button" class="flex items-center gap-1.5 rounded px-2.5 hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
                :class="source === o.id ? 'bg-accent font-medium text-accent-foreground' : 'text-muted-foreground'" :aria-pressed="source === o.id" @click="source = o.id"
              >
                {{ o.label }}<span class="text-xs font-normal tabular-nums opacity-70">{{ o.count }}</span>
              </button>
            </div>
          </div>
          <div v-if="kinds.length > 0" class="flex flex-wrap gap-1.5" role="group" aria-label="Types de pièces">
            <button
              v-for="k in [{ id: ALL, label: 'Tout', count: scope.length }, ...kinds]" :key="k.id" type="button"
              class="flex items-center gap-1.5 rounded-full border px-3 py-1 text-sm focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
              :class="type === k.id ? 'border-primary bg-primary font-medium text-primary-foreground' : 'border-border bg-card hover:bg-accent'" :aria-pressed="type === k.id" @click="kind = k.id"
            >
              {{ k.label }}<span class="text-xs font-normal tabular-nums opacity-70">{{ k.count }}</span>
            </button>
          </div>
          <div ref="list" class="min-h-0 flex-1 overflow-y-auto">
            <GroupedList :groups="groups" :selected="selected?.key ?? null" @select="selectedKey = $event" @open="take">
              <template #after="{ item }">
                <span v-if="fetching === item.id" class="shrink-0 text-xs tabular-nums">{{ percent }}</span>
                <span v-else-if="byKey.get(item.id)" class="shrink-0 text-xs" :class="byKey.get(item.id)!.file.status === 'outdated' ? 'text-status-warn' : 'text-muted-foreground'">{{ STATUS[byKey.get(item.id)!.file.status] }}</span>
                <OnlineSourceBadge v-if="byKey.get(item.id)" :source="byKey.get(item.id)!.file.source" />
              </template>
            </GroupedList>
            <p v-if="entries.length === 0" class="px-2 py-4 text-xs text-muted-foreground">Rien ne correspond.</p>
          </div>
        </div>

        <div class="flex min-h-0 flex-col gap-3 border-l border-border p-3">
          <template v-if="selected">
            <OnlineDetails :key="selected.key" :file="selected.file" :facts="facts" class="min-h-0 flex-1 overflow-y-auto" />
            <p v-if="failure" role="alert" class="text-xs wrap-anywhere text-destructive">{{ failure }}</p>
            <p v-if="fetching" role="status" class="text-xs text-muted-foreground tabular-nums">{{ progress < 1 ? `Téléchargement : ${percent}` : "Lecture du fichier…" }}</p>
            <Button :disabled="fetching !== null" @click="take(selected.key)">{{ ACTIONS[selected.file.status] }} ({{ formatMegabytes(selected.file.bytes) }})</Button>
          </template>
        </div>
      </div>
    </DialogContent>
  </Dialog>
</template>
