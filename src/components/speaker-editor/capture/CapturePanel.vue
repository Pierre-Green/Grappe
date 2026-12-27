<script setup lang="ts">
// L'assistant de mesure, à la place des propriétés.
import { computed, ref, watch } from "vue";
import { XIcon } from "@lucide/vue";
import ConfirmButton from "@/components/common/ConfirmButton.vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { CaptureSummary, NewSetFields } from "@/lib/types";
import { useSpeakerEditor } from "../context";
import { count, originName, plural } from "../labels";
import SetFields from "../panels/SetFields.vue";
import AudioSettings from "./AudioSettings.vue";
import BenchPlan from "./BenchPlan.vue";
import PointList from "./PointList.vue";
import type { BalloonUse as Use } from "../useSpeakerDocument";
import BalloonUse from "../panels/BalloonUse.vue";
import type { CaptureMode } from "./useCapture";

const emit = defineEmits<{ folder: [] }>();
const { document: doc, capture } = useSpeakerEditor();
const { data } = doc;
const { mode, originId, points, point, selected, running, busy, started, remaining, ready, simulated, state, kept, files, secondsLeft, planned, trouble, axisOnly, sheetShape } = capture;

const MODES: { value: CaptureMode; label: string }[] = [
  { value: "points", label: "Mesurer" },
  { value: "files", label: "Fichiers" },
  { value: "bench", label: "Rototomatic" },
];
const chosen = computed({ get: () => mode.value, set: capture.setMode });

const done = computed(() => points.value.length - remaining.value.length);
const left = computed(() => {
  const minutes = Math.ceil(secondsLeft.value / 60);
  if (minutes < 60) return `${minutes} min`;
  return `${Math.floor(minutes / 60)} h ${String(minutes % 60).padStart(2, "0")}`;
});
const named = computed(() => files.value?.guessed.filter((g) => g.found).length ?? 0);
/** Deux courbes au même endroit : l'une des deux est mal placée. */
const stacked = computed(() => points.value.length - new Set(points.value.map((p) => Object.values(p.mic).join())).size);
const others = computed(() => kept.value.filter((k) => k.id !== state.value?.id));
const when = (k: CaptureSummary) => new Date(k.changedMs).toLocaleString("fr-FR", { dateStyle: "short", timeStyle: "short" });
const size = (k: CaptureSummary) => `${count(Math.max(1, Math.round(k.bytes / 1e6)))} Mo`;

/** Le relevé en préparation, une fois qu'on veut l'enregistrer. */
const form = ref<NewSetFields | null>(null);
const use = ref<Use>({ make: true, alone: true });
function prepareSave() {
  form.value = capture.fields();
  // Une réponse dans l'axe s'ajoute aux relevés de forme ; une nouvelle forme les remplace.
  use.value = { make: true, alone: !axisOnly.value || sheetShape.value };
}
const canSave = computed(() => !!files.value || (!!state.value && started.value));
watch([mode, running, files, () => state.value?.id], () => (form.value = null));
const bandHz = computed((): [number, number] => files.value?.bandHz ?? state.value?.bandHz ?? [20, 20000]);
async function save() {
  if (form.value && (await capture.save(form.value, use.value))) form.value = null;
}
</script>

<template>
  <div class="flex flex-col gap-4 text-sm">
    <div class="flex items-center justify-between">
      <h2 class="font-semibold">Assistant de mesure</h2>
      <Button size="icon-xs" variant="ghost" aria-label="Fermer l'assistant" @click="capture.close"><XIcon /></Button>
    </div>
    <fieldset :disabled="running"><SegmentedControl v-model="chosen" label="Façon de mesurer" :options="MODES" /></fieldset>

    <div class="flex flex-col gap-1">
      <Label class="text-xs text-muted-foreground">Angles et distance comptés depuis</Label>
      <Select v-model="originId" :disabled="running">
        <SelectTrigger class="w-full" aria-label="Origine"><SelectValue>{{ originName(data?.origins ?? [], originId) }}</SelectValue></SelectTrigger>
        <SelectContent><SelectItem v-for="o in data?.origins" :key="o.id" :value="o.id">{{ o.name }}</SelectItem></SelectContent>
      </Select>
    </div>

    <!-- À la main, un micro et un sweep. -->
    <template v-if="mode === 'points'">
      <section class="flex flex-col gap-2">
        <div class="flex items-center justify-between">
          <h3 class="text-xs font-medium">Positions du micro</h3>
          <Button size="xs" variant="outline" :disabled="running" @click="capture.add">+ Position</Button>
        </div>
        <PointList />
      </section>
      <details class="border-t pt-3" :open="!ready || !started">
        <summary class="mb-3 cursor-pointer text-xs font-medium">Carte son et sweep</summary>
        <AudioSettings />
      </details>
      <div class="flex flex-col gap-2">
        <Button :disabled="!ready || running || busy || !point" @click="capture.run([selected])">
          {{ running ? "Mesure en cours…" : `${point?.done ? "Refaire" : "Mesurer"} la position ${selected + 1}` }}
        </Button>
        <p v-if="!simulated" class="text-xs text-muted-foreground">
          Le sweep sort tout de suite de l'enceinte. Commence bas, puis monte le niveau.
        </p>
      </div>
    </template>

    <!-- Des courbes déjà mesurées ailleurs. -->
    <template v-else-if="mode === 'files'">
      <template v-if="files">
        <p class="text-xs text-muted-foreground">
          {{ plural(files.curves, "courbe") }}. Dis où était le micro pour chacune.
          <template v-if="named > 0">{{ named === files.curves ? "Les angles viennent des noms" : `${named} sont placées d'après leur nom` }} : vérifie-les.</template>
        </p>
        <PointList />
        <p v-if="stacked > 0" role="status" class="text-xs text-status-warn">{{ plural(stacked, "courbe") }} à la même place qu'une autre.</p>
        <details v-if="files.errors.length > 0" class="text-xs">
          <summary class="cursor-pointer text-status-warn">{{ plural(files.errors.length, "fichier") }} laissé(s) de côté</summary>
          <ul class="mt-1 text-muted-foreground"><li v-for="e in files.errors" :key="e.file">{{ e.file }} : {{ e.reason }}</li></ul>
        </details>
      </template>
      <p v-else class="text-xs text-muted-foreground">
        Réponses en fréquence en texte : fréquence, niveau en dB, et phase si elle y est (txt, frd, csv).
      </p>
      <div class="flex gap-2">
        <Button class="flex-1" :variant="files ? 'outline' : 'default'" :disabled="busy" @click="capture.pickFiles">
          {{ files ? "Autres fichiers" : "Choisir les fichiers" }}
        </Button>
        <Button v-if="!files" class="flex-1" variant="outline" :disabled="busy" title="Des centaines de courbes, avec les angles dans leurs noms" @click="emit('folder')">Dossier entier</Button>
      </div>
    </template>

    <!-- Le banc fait la série. -->
    <template v-else>
      <p v-if="!simulated" class="rounded-lg bg-muted p-3 text-xs">
        Aucun banc motorisé n'est encore branché au logiciel. En attendant, choisis « Enceinte simulée » en entrée pour répéter une série complète.
      </p>
      <BenchPlan v-if="planned" />
      <p v-else class="text-xs text-muted-foreground">Prise reprise : ses {{ count(points.length) }} positions sont déjà fixées.</p>
      <details class="border-t pt-3" :open="!simulated">
        <summary class="mb-3 cursor-pointer text-xs font-medium">Carte son et sweep</summary>
        <AudioSettings />
      </details>
      <div class="flex flex-col gap-1.5 text-xs tabular-nums">
        <div class="h-1.5 overflow-hidden rounded-full bg-muted" role="progressbar" :aria-valuenow="done" :aria-valuemax="points.length" aria-label="Avancement">
          <div class="h-full bg-primary" :style="{ width: `${(100 * done) / Math.max(1, points.length)}%` }" />
        </div>
        <div class="flex justify-between text-muted-foreground">
          <span>{{ count(done) }} / {{ plural(points.length, "position") }}</span>
          <span v-if="remaining.length > 0" title="Pour un banc à 20° par seconde ; la simulation va plus vite">environ {{ left }} avec un vrai banc</span>
        </div>
      </div>
      <Button v-if="running" variant="outline" @click="capture.stop">Mettre en pause</Button>
      <Button v-else-if="remaining.length > 0" :disabled="!simulated || busy || points.length === 0" @click="capture.run(remaining)">
        {{ started ? "Continuer" : "Lancer la série" }}
      </Button>
    </template>

    <p v-if="trouble" role="alert" class="text-xs text-destructive">{{ trouble }}</p>

    <section v-if="canSave && !running" class="flex flex-col gap-3 border-t pt-3">
      <template v-if="form">
        <h3 class="font-medium">Enregistrer dans les mesures</h3>
        <SetFields v-model="form" v-model:axis="form.axis" :band-hz="bandHz" :fixed-origin="true" :axis-only="axisOnly" />
        <BalloonUse v-model="use" :way="form.way" />
        <div class="flex gap-2">
          <Button variant="ghost" :disabled="busy" @click="form = null">Annuler</Button>
          <Button class="flex-1" :disabled="busy" @click="save">{{ busy ? "Écriture…" : use.make ? "Enregistrer et fabriquer" : "Enregistrer" }}</Button>
        </div>
      </template>
      <div v-else class="flex gap-2">
        <Button class="flex-1" :variant="remaining.length > 0 && mode === 'bench' ? 'outline' : 'default'" @click="prepareSave">Enregistrer…</Button>
        <Button v-if="!files" variant="ghost" title="Ce qui est pris reste dans les prises gardées" @click="capture.restart">Recommencer</Button>
      </div>
    </section>

    <section v-if="others.length > 0 && !running && mode !== 'files'" class="flex flex-col gap-1 border-t pt-3">
      <h3 class="text-xs font-medium">Prises gardées</h3>
      <div v-for="k in others" :key="k.id" class="flex items-center gap-2 text-xs">
        <span class="min-w-0 flex-1 tabular-nums">
          {{ when(k) }}<br />
          <span class="text-muted-foreground">
            {{ k.simulated ? "Simulation" : k.mode === "bench" ? "Rototomatic" : "À la main" }} · {{ count(k.done) }}/{{ count(k.positions) }} · {{ size(k) }}
          </span>
        </span>
        <Button size="xs" variant="outline" @click="capture.resume(k.id)">Reprendre</Button>
        <ConfirmButton question="Supprimer" @confirm="capture.discard(k.id)" />
      </div>
    </section>
  </div>
</template>
