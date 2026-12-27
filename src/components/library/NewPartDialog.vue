<script setup lang="ts">
// Une pièce de zéro : ce qui ne se devine pas est demandé, le reste est proposé par
// Rust et se corrige dans l'éditeur.
import { computed, ref, useId, watch } from "vue";
import NumField from "@/components/common/NumField.vue";
import OptionalField from "@/components/common/OptionalField.vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { api } from "@/lib/api";
import type { PartKey, SpeakerKind } from "@/lib/types";
import { useBuiltinsStore } from "@/stores/builtins";
import { useBumperBarModelsStore, useBumperModelsStore, useCabinetsStore, useSpeakerModelsStore } from "@/stores/library";

const open = defineModel<boolean>("open", { required: true });
const emit = defineEmits<{ created: [part: PartKey] }>();

type Kind = SpeakerKind | "bumper" | "bar";
type Box = { width: number; height: number; depth: number; totalVerticalAngle: number };
/** Cotes courantes, à remplacer. */
const KINDS: Record<Kind, { label: string; name: string; box?: Box }> = {
  lineSource: { label: "Line source", name: "Nouvelle line source", box: { width: 1000, height: 300, depth: 500, totalVerticalAngle: 10 } },
  constantCurvature: { label: "CCA", name: "Nouvelle CCA", box: { width: 900, height: 450, depth: 550, totalVerticalAngle: 15 } },
  subwoofer: { label: "Sub", name: "Nouveau sub", box: { width: 1000, height: 600, depth: 800, totalVerticalAngle: 0 } },
  pointSource: { label: "Point source", name: "Nouvelle point source", box: { width: 350, height: 600, depth: 400, totalVerticalAngle: 0 } },
  bumper: { label: "Bumper", name: "Nouveau bumper" },
  bar: { label: "Barre de déport", name: "Nouvelle barre" },
};
const [speakers, bumpers, cabinets] = [useSpeakerModelsStore(), useBumperModelsStore(), useCabinetsStore()];

const [bars, builtins] = [useBumperBarModelsStore(), useBuiltinsStore()];

const kind = ref<Kind>("lineSource");
const name = ref("");
const box = ref<Box>({ ...KINDS.lineSource.box! });
const massKg = ref<number | null>(null);
const wllKg = ref<number | null>(null);
const length = ref(1500);
/** Pour un sub ou une point source : avec accastillage, ou simplement posé. */
const hangs = ref(false);
const on = ref<string | null>(null);
const busy = ref(false);
const error = ref<string | null>(null);
const nameId = useId();

const isDirect = computed(() => kind.value === "subwoofer" || kind.value === "pointSource");
const isRigging = computed(() => kind.value === "bumper" || kind.value === "bar");
const hosts = computed(() => (kind.value === "bumper" ? speakers.items : kind.value === "bar" ? bumpers.items : []));
const withHoles = computed(() => !isDirect.value || hangs.value);
/** Le bumper choisi ne prendra pas la barre tout seul. */
const barNote = computed(() => {
  const bumper = kind.value === "bar" ? bumpers.items.find((b) => b.id === on.value) : undefined;
  if (!bumper) return null;
  if (builtins.isBuiltin("bumpers", bumper.id)) return `${bumper.name} est d'origine et garde sa barre. Pour utiliser celle-ci, duplique le bumper et choisis-la dans son éditeur.`;
  const taken = bumper.bumperBarId || bars.items.some((b) => b.compatibleBumpers.some((c) => c.bumperModelId === bumper.id));
  return taken ? `${bumper.name} a déjà une barre. Pour passer à celle-ci, choisis-la dans l'éditeur du bumper.` : null;
});
const ready = computed(
  () => name.value.trim() !== "" && massKg.value !== null && (!isRigging.value || (wllKg.value !== null && on.value !== null)),
);

watch([open, kind], ([now], [before]) => {
  if (!now) return;
  if (!before) [massKg.value, wllKg.value, hangs.value] = [null, null, false];
  const chosen = KINDS[kind.value];
  name.value = chosen.name;
  if (chosen.box) box.value = { ...chosen.box };
  on.value = hosts.value[0]?.id ?? null;
  error.value = null;
});

async function create() {
  if (!ready.value || busy.value) return;
  busy.value = true;
  error.value = null;
  const base = { id: crypto.randomUUID(), name: name.value.trim(), massKg: massKg.value! };
  try {
    let made: PartKey["kind"];
    if (kind.value === "bumper") {
      made = "bumpers";
      await api.createBumper({ ...base, wllKg: wllKg.value! }, on.value!);
    } else if (kind.value === "bar") {
      made = "bumperBars";
      await api.createBumperBar({ ...base, wllKg: wllKg.value!, length: length.value }, on.value!);
    } else if (withHoles.value) {
      made = "speakers";
      await api.createSpeaker({ ...base, ...box.value, kind: kind.value });
    } else {
      made = "cabinets";
      const { totalVerticalAngle: _, ...size } = box.value;
      await cabinets.save(
        kind.value === "subwoofer"
          ? { ...base, ...size, kind: "subwoofer", bandHz: [30, 100], coverageHorizontalDeg: 360, coverageVerticalDeg: 360 }
          : { ...base, ...size, kind: "pointSource", bandHz: [60, 18000], coverageHorizontalDeg: 90, coverageVerticalDeg: 60 },
      );
    }
    open.value = false;
    emit("created", { kind: made, id: base.id });
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>Nouvelle pièce</DialogTitle>
        <DialogDescription>Quelques cotes pour commencer. Le reste se règle dans l'éditeur, qui s'ouvre ensuite.</DialogDescription>
      </DialogHeader>
      <form class="grid grid-cols-[10rem_1fr] gap-4" @submit.prevent="create">
        <div role="group" aria-label="Type de pièce" class="flex flex-col gap-0.5 border-r border-border pr-3 text-sm">
          <button
            v-for="(k, id) in KINDS" :key="id" type="button" :aria-pressed="kind === id"
            class="rounded-md px-2 py-1.5 text-left hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
            :class="kind === id ? 'bg-accent font-medium text-accent-foreground' : ''" @click="kind = id"
          >
            {{ k.label }}
          </button>
        </div>
        <div class="flex min-h-72 flex-col gap-3 text-sm">
          <div class="flex flex-col gap-1">
            <Label :for="nameId" class="text-xs text-muted-foreground">Nom</Label>
            <Input :id="nameId" v-model="name" />
          </div>
          <template v-if="isRigging">
            <div class="flex flex-col gap-1">
              <span class="text-xs text-muted-foreground">{{ kind === "bumper" ? "Se goupille sur l'enceinte" : "Se goupille sur le bumper" }}</span>
              <Select v-if="hosts.length > 0" :model-value="on ?? undefined" @update:model-value="on = String($event)">
                <SelectTrigger class="w-full" aria-label="Se goupille sur"><SelectValue /></SelectTrigger>
                <SelectContent><SelectItem v-for="h in hosts" :key="h.id" :value="h.id">{{ h.name }}</SelectItem></SelectContent>
              </Select>
              <p v-else class="text-xs text-status-warn">La bibliothèque n'en a pas : crée-la d'abord.</p>
            </div>
            <p v-if="barNote" class="text-xs text-muted-foreground">{{ barNote }}</p>
            <div class="grid grid-cols-2 gap-2">
              <NumField v-if="kind === 'bar'" v-model="length" label="Longueur" unit="mm" :step="10" :min="200" :max="10000" />
              <OptionalField v-model="massKg" label="Masse" unit="kg" empty="À renseigner" :step="0.1" :min="0.1" :max="5000" />
              <OptionalField v-model="wllKg" label="CMU par point" unit="kg" empty="À renseigner" :step="50" :min="1" :max="100000" tip="Charge maximale d'utilisation de chaque trou d'accroche. Elle vient de ton calcul ou de ton essai." />
            </div>
          </template>
          <template v-else>
            <div class="grid grid-cols-2 gap-2">
              <NumField v-model="box.width" label="Largeur" unit="mm" :step="1" :min="50" :max="5000" />
              <NumField v-model="box.height" label="Hauteur" unit="mm" :step="1" :min="50" :max="5000" />
              <NumField v-model="box.depth" label="Profondeur" unit="mm" :step="1" :min="50" :max="5000" />
              <OptionalField v-model="massKg" label="Masse" unit="kg" empty="À renseigner" :step="0.1" :min="0.1" :max="2000" />
              <NumField v-if="withHoles" v-model="box.totalVerticalAngle" label="Dièdre" unit="°" :step="0.5" :min="0" :max="90" tip="Angle total entre faces haute et basse de l'enceinte." />
            </div>
            <label v-if="isDirect" class="flex items-center gap-2 text-xs"><Checkbox v-model="hangs" />Se monte en grappe, avec accastillage</label>
          </template>
          <p v-if="withHoles" class="text-xs text-muted-foreground">
            {{ isRigging ? "Les trous sont placés pour tomber en face." : "La charnière, la couronne et la barre arrière sont proposées pour que la pièce se monte." }}
            Ce sont des cotes de départ : relis-les toutes avant de te fier aux charges.
          </p>
          <p v-if="error" role="alert" class="text-xs text-destructive">{{ error }}</p>
          <div class="mt-auto flex justify-end gap-2">
            <Button type="button" variant="outline" @click="open = false">Annuler</Button>
            <Button type="submit" :disabled="!ready || busy">Créer</Button>
          </div>
        </div>
      </form>
    </DialogContent>
  </Dialog>
</template>
