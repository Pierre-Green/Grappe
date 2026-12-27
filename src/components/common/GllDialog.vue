<script setup lang="ts">
// Un GLL ouvert : quelles caisses en prendre. Un même fichier décrit souvent des dizaines de
// versions d'une enceinte, une par préréglage ou réglage de guide.
import { computed, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { api } from "@/lib/api";
import { formatKg } from "@/lib/format";
import type { GllAction, GllBox, GllContent, GllExisting, GllWanted } from "@/lib/types";

const content = defineModel<GllContent | null>("content", { required: true });
const { several, take } = defineProps<{
  /** Chaque caisse choisie devient une enceinte. Sinon, une seule donne son ballon. */
  several?: boolean;
  take: (content: GllContent, wanted: GllWanted[], frames: GllWanted[]) => Promise<void>;
}>();

const search = ref("");
const chosen = ref<number[]>([]);
/** Les bumpers voulus. `null` : pas touchés, chaque boîte prend le premier qui la porte. */
const picked = ref<number[] | null>(null);
const busy = ref(false);
const error = ref<string | null>(null);

/** Le dernier ouvert : il reste affiché le temps que la fenêtre se ferme. */
const shown = ref<GllContent | null>(null);
const open = computed({ get: () => content.value !== null, set: (v) => !v && !busy.value && (content.value = null) });
watch(content, (now, before) => {
  if (before) void api.closeGll(before.ticket);
  if (!now) return;
  shown.value = now;
  picked.value = null;
  void findExisting(now);
  [search.value, error.value] = ["", null];
  const usable = now.boxes.flatMap((b, i) => (refusal(b) ? [] : [i]));
  chosen.value = usable.length === 1 ? usable : [];
});

/** Ce que la bibliothèque a déjà sous le même nom, par rang. `null` : pas encore su. */
const existing = ref<{ boxes: (GllExisting | null)[]; frames: (GllExisting | null)[] } | null>(null);
/** Ce qu'on en fait, par identifiant de la pièce qui existe. Rien n'est choisi d'avance. */
const actions = ref<Record<string, GllAction>>({});
async function findExisting(now: GllContent) {
  [existing.value, actions.value] = [null, {}];
  if (!several) return;
  try {
    const found = await api.findGllExisting(now.ticket, now.boxes.map((_, i) => i), now.frames.map((_, i) => i));
    if (content.value !== now) return;
    existing.value = found;
    // Une mise à jour : ce qu'on en avait pris est coché.
    const mine = (all: (GllExisting | null)[]) => all.flatMap((e, i) => (e && now.imported.includes(e.id) ? [i] : []));
    if (now.imported.length === 0 || chosen.value.length > 0) return;
    chosen.value = mine(found.boxes);
    picked.value = mine(found.frames);
  } catch (e) {
    if (content.value === now) error.value = String(e);
  }
}

/** Une enceinte se pose avec ses cotes ; un ballon seul s'en passe. */
const refusal = (b: GllBox) => b.refusal ?? (several && !b.sizeMm ? "ses cotes sont illisibles" : null);
const listed = computed(() => {
  const words = search.value.toLowerCase().split(/\s+/).filter(Boolean);
  const all = shown.value?.boxes.map((box, index) => ({ box, index })) ?? [];
  return all.filter(({ box }) => words.every((w) => `${box.name} ${box.detail}`.toLowerCase().includes(w)));
});
const offered = computed(() => {
  const all = shown.value?.frames.map((frame, index) => ({ frame, index })) ?? [];
  return several ? all.filter(({ frame }) => frame.boxes.some((b) => chosen.value.includes(b))) : [];
});
const frames = computed(() => {
  const first = chosen.value.flatMap((box) => offered.value.find(({ frame }) => frame.boxes.includes(box))?.index ?? []);
  const wanted = picked.value ?? first;
  return offered.value.flatMap(({ index }) => (wanted.includes(index) ? [index] : []));
});
function toggleFrame(index: number) {
  picked.value = frames.value.includes(index) ? frames.value.filter((i) => i !== index) : [...frames.value, index];
}
const holes = (n: number) => (n === 0 ? "trous de levage proposés" : n === 1 ? "1 trou de levage" : `${n} trous de levage`);
function facts(b: GllBox) {
  const size = b.sizeMm && `${b.sizeMm.join(" × ")} mm`;
  return [b.detail !== b.name && b.detail, size, b.massKg && formatKg(b.massKg)].filter(Boolean).join(" · ");
}
function toggle(index: number) {
  if (!several) chosen.value = [index];
  else chosen.value = chosen.value.includes(index) ? chosen.value.filter((i) => i !== index) : [...chosen.value, index];
}

const conflicts = computed(() => {
  const boxes = chosen.value.map((i) => ({ name: shown.value!.boxes[i].name, known: existing.value?.boxes[i] }));
  const cadres = frames.value.map((i) => ({ name: shown.value!.frames[i].name, known: existing.value?.frames[i] }));
  return [...boxes, ...cadres].flatMap(({ name, known }) => (known ? [{ name, known }] : []));
});
const options = (known: GllExisting): { value: GllAction; label: string }[] => [
  ...(known.replaceable ? [{ value: "replace" as const, label: "Remplacer la mienne" }] : []),
  { value: "copy", label: `Faire une copie, « ${known.copyName} »` },
  { value: "keep", label: "Ne pas importer" },
];
const ALL: [GllAction, string][] = [["replace", "Tout remplacer"], ["copy", "Tout copier"], ["keep", "Ne rien importer de ceux-là"]];
/** Une pièce qui ne se remplace pas garde son choix. */
function chooseAll(action: GllAction) {
  for (const { known } of conflicts.value) if (action !== "replace" || known.replaceable) actions.value[known.id] = action;
}
const undecided = computed(() => conflicts.value.some(({ known }) => !actions.value[known.id]));
const replaced = computed(() => conflicts.value.filter(({ known }) => actions.value[known.id] === "replace").map((c) => c.name));
const list = (words: string[]) => words.join(", ").replace(/, ([^,]*)$/, " et $1");
function wanted(index: number, known: GllExisting | null | undefined): GllWanted {
  const action = known ? actions.value[known.id] : "add";
  return { index, action, id: known && action !== "copy" ? known.id : crypto.randomUUID() };
}
const wantedBoxes = () => chosen.value.map((i) => wanted(i, existing.value?.boxes[i]));
const wantedFrames = () => frames.value.map((i) => wanted(i, existing.value?.frames[i]));
const count = computed(() => chosen.value.length + frames.value.length - conflicts.value.filter(({ known }) => actions.value[known.id] === "keep").length);
const ready = computed(() => chosen.value.length > 0 && (!several || (existing.value !== null && !undecided.value && count.value > 0)));

async function run() {
  busy.value = true;
  error.value = null;
  try {
    await take(content.value!, wantedBoxes(), wantedFrames());
    content.value = null;
  } catch (e) {
    error.value = String(e);
  }
  busy.value = false;
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>{{ several ? "Importer des enceintes d'un GLL" : "Prendre le ballon d'un GLL" }}</DialogTitle>
        <DialogDescription>
          {{ shown?.file }}, {{ shown?.company }}.
          {{ several ? "Chaque caisse choisie devient une enceinte, avec ses cotes, sa masse, son modèle 3D et son ballon." : "Choisis la caisse qui décrit cette enceinte." }}
        </DialogDescription>
      </DialogHeader>
      <Input v-if="(shown?.boxes.length ?? 0) > 8" v-model="search" type="search" placeholder="Chercher une version" aria-label="Chercher dans le GLL" />
      <div :role="several ? 'group' : 'radiogroup'" aria-label="Caisses du GLL" class="flex max-h-96 flex-col gap-0.5 overflow-y-auto rounded-lg border border-border p-1">
        <button
          v-for="{ box, index } in listed" :key="index" type="button" :role="several ? 'checkbox' : 'radio'" :aria-checked="chosen.includes(index)"
          :disabled="!!refusal(box) || busy" class="rounded-md px-3 py-1.5 text-left text-sm enabled:hover:bg-accent disabled:opacity-60"
          :class="chosen.includes(index) ? 'bg-accent text-accent-foreground' : ''" @click="toggle(index)"
        >
          <span class="flex items-baseline gap-2 font-medium"><span class="w-3 shrink-0" aria-hidden="true">{{ chosen.includes(index) ? "✓" : "" }}</span>{{ box.name }}<span v-if="existing?.boxes[index]" class="ml-auto shrink-0 text-xs font-normal text-muted-foreground">Tu l'as déjà</span></span>
          <span class="block pl-5 text-xs text-muted-foreground">{{ refusal(box) ?? facts(box) }}</span>
        </button>
        <p v-if="listed.length === 0" class="px-3 py-2 text-xs text-muted-foreground">Rien ne correspond.</p>
      </div>
      <div v-if="offered.length > 0" class="flex flex-col gap-1">
        <h3 class="text-xs font-medium">Bumpers pour les accrocher</h3>
        <div role="group" aria-label="Bumpers du GLL" class="flex max-h-40 flex-col gap-0.5 overflow-y-auto rounded-lg border border-border p-1">
          <button
            v-for="{ frame, index } in offered" :key="index" type="button" role="checkbox" :aria-checked="frames.includes(index)" :disabled="busy"
            class="rounded-md px-3 py-1.5 text-left text-sm enabled:hover:bg-accent disabled:opacity-60"
            :class="frames.includes(index) ? 'bg-accent text-accent-foreground' : ''" @click="toggleFrame(index)"
          >
            <span class="flex items-baseline gap-2 font-medium"><span class="w-3 shrink-0" aria-hidden="true">{{ frames.includes(index) ? "✓" : "" }}</span>{{ frame.name }}<span v-if="existing?.frames[index]" class="ml-auto shrink-0 text-xs font-normal text-muted-foreground">Tu l'as déjà</span></span>
            <span class="block pl-5 text-xs text-muted-foreground">{{ frame.massKg === null ? "masse inconnue" : formatKg(frame.massKg) }} · {{ holes(frame.pickups) }}</span>
          </button>
        </div>
      </div>
      <section v-if="conflicts.length > 0" class="flex flex-col gap-1.5" aria-label="Déjà dans ta bibliothèque">
        <div class="flex items-center justify-between gap-2">
          <h3 class="text-xs font-medium">Déjà dans ta bibliothèque : que faire ?</h3>
          <div v-if="conflicts.length > 1" class="flex gap-1">
            <Button v-for="[action, label] in ALL" :key="action" size="xs" variant="outline" :disabled="busy" @click="chooseAll(action)">{{ label }}</Button>
          </div>
        </div>
        <ul class="max-h-48 divide-y divide-border overflow-y-auto rounded-lg border border-border">
          <li v-for="{ name, known } in conflicts" :key="known.id" class="flex items-center gap-3 px-3 py-1.5 text-sm">
            <span class="min-w-0 flex-1 truncate" :title="name">{{ name }}</span>
            <Select :model-value="actions[known.id]" :disabled="busy" @update:model-value="actions[known.id] = $event as GllAction">
              <SelectTrigger size="sm" class="w-64 shrink-0" :aria-label="`Que faire de ${name}`"><SelectValue placeholder="Choisir…" /></SelectTrigger>
              <SelectContent><SelectItem v-for="o in options(known)" :key="o.value" :value="o.value">{{ o.label }}</SelectItem></SelectContent>
            </Select>
          </li>
        </ul>
        <p v-if="replaced.length > 0" class="text-xs text-status-warn">
          Tes réglages de {{ list(replaced) }} seront perdus, sauf la marque, les étiquettes et les mesures. Les projets qui s'en servent
          gardent leur version, et te proposeront la nouvelle.
        </p>
      </section>
      <p v-if="several" class="text-xs text-muted-foreground">
        Une boîte de line array prend les angles prévus par le constructeur. Un GLL ne dit pas comment elle se goupille, ni la charge
        maximale d'un bumper : les trous proposés sont à relire, et d'ici là les charges restent provisoires. Pour accrocher deux
        modèles différents l'un sous l'autre, coche-les ensemble.
      </p>
      <p v-if="error" role="alert" class="text-xs wrap-anywhere text-destructive">{{ error }}</p>
      <div class="flex justify-end gap-2">
        <Button variant="outline" :disabled="busy" @click="open = false">Annuler</Button>
        <Button :disabled="busy || !ready" @click="run">
          {{ busy ? "Lecture des ballons…" : several ? `Importer (${count})` : "Prendre ce ballon" }}
        </Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
