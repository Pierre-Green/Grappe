<script setup lang="ts">
// D'où part un ballon : ce que tu sais de l'enceinte, et ce que l'application complète.
// Rien ne change avant de choisir une action.
import { computed, ref, watch } from "vue";
import GllDialog from "@/components/common/GllDialog.vue";
import NumField from "@/components/common/NumField.vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { setSpeakerKind, speakerKind } from "@/lib/sources";
import type { Coverage, Symmetry } from "@/lib/types";
import type { CaptureMode } from "../capture/useCapture";
import { useSpeakerEditor } from "../context";
import { SYMMETRIES } from "../labels";

type Start = "omni" | "cone" | "cuts" | "bench" | "file" | "gll";
const emit = defineEmits<{ folder: [] }>();
const { document: doc, capture } = useSpeakerEditor();
const { speaker, cabinet, data, readonly, gll } = doc;

const STARTS: { value: Start; label: string; given: string; filled: string }[] = [
  { value: "omni", label: "Omni", given: "Une bande, ou une mesure dans l'axe", filled: "Même niveau partout, pour un sub" },
  { value: "cone", label: "Axe et dispersion", given: "Les ouvertures, et une mesure dans l'axe si tu en as une", filled: "La forme autour de l'axe" },
  { value: "cuts", label: "Deux coupes", given: "L'horizontale et la verticale", filled: "Les directions entre les deux" },
  { value: "bench", label: "Rototomatic", given: "La sphère, entière ou en partie", filled: "Les trous, par symétrie ou d'après la fiche" },
  { value: "file", label: "Fichier .grain", given: "Un ballon déjà fait", filled: "Seulement ce qu'il ne couvre pas" },
  { value: "gll", label: "Fichier GLL", given: "Le GLL d'EASE du constructeur", filled: "Seulement ce qu'il ne couvre pas" },
];
const open = ref(false);
const chosen = ref<Start>("omni");
/** Copie de la fiche : elle n'est écrite qu'avec une action. */
const form = ref({ bandHz: [30, 100] as [number, number], horizontal: 90, vertical: 60, mouth: 0, symmetry: "quarter" as Symmetry });

const kind = computed(() => (speaker.value ? speakerKind(speaker.value) : cabinet.value?.kind));
const guide = computed(() => kind.value === "lineSource" || kind.value === "cca");
function start() {
  const [s, c] = [speaker.value?.acoustics, cabinet.value];
  const front = s?.guideMeasurement;
  form.value = {
    bandHz: [...(s?.direct?.bandHz ?? c?.bandHz ?? [30, 100])] as [number, number],
    horizontal: s?.directivityHorizontal || c?.coverageHorizontalDeg || 90,
    vertical: s?.directivityVertical || c?.coverageVerticalDeg || 60,
    mouth: front?.acousticMouthHeightMm ?? s?.wgOutputHeight ?? 0,
    symmetry: "quarter",
  };
  chosen.value = kind.value === "subwoofer" ? "omni" : "cone";
  open.value = true;
}
defineExpose({ start });
/** Le ballon vient d'un fichier : la fiche n'a rien à dire. */
const fromFile = computed(() => chosen.value === "file" || chosen.value === "gll");

/** Le type que prend l'enceinte : un guide reste un guide, sauf en omni. */
const next = computed(() => {
  if (chosen.value === "omni") return "subwoofer" as const;
  if (chosen.value === "cone" && !guide.value) return "pointSource" as const;
  return kind.value;
});
const changesKind = computed(() => next.value !== kind.value);
/** La bande d'un sub ne vaut rien pour une point source, et l'inverse. */
watch([changesKind, next], ([changes, to]) => {
  if (to !== "subwoofer" && to !== "pointSource") return;
  const known = speaker.value?.acoustics.direct?.bandHz ?? cabinet.value?.bandHz;
  form.value.bandHz = !changes && known ? [known[0], known[1]] : to === "subwoofer" ? [30, 100] : [60, 18000];
});
const locked = computed(() => readonly.value && changesKind.value);
const needsMouth = computed(() => guide.value && chosen.value !== "omni" && !fromFile.value);
const missing = computed(() => {
  if (locked.value) return "Cette fiche est livrée avec l'application : duplique l'enceinte pour en changer le type.";
  if (needsMouth.value && form.value.mouth <= 0) return "Il faut la hauteur de bouche du guide : le ballon est découpé en tranches sur cette hauteur.";
  return null;
});
const imported = computed(() => data.value?.balloons && !data.value.balloons.madeFrom);
const shaped = computed(() => data.value?.measurements.filter((m) => m.predictionHz) ?? []);

/** Écrit dans la fiche ce qui a été dit ici. */
function write() {
  if (readonly.value || fromFile.value) return;
  const { bandHz, horizontal, vertical, mouth } = form.value;
  const [s, c] = [speaker.value, cabinet.value];
  if (s) {
    if (changesKind.value) setSpeakerKind(s, next.value!);
    const a = s.acoustics;
    if (a.direct) a.direct.bandHz = [...bandHz];
    if (chosen.value === "cone") {
      a.directivityHorizontal = horizontal;
      if (kind.value !== "lineSource") a.directivityVertical = vertical;
    }
    if (needsMouth.value) {
      if (a.guideMeasurement) a.guideMeasurement.acousticMouthHeightMm = mouth;
      else a.wgOutputHeight = mouth;
    }
  } else if (c) {
    if (changesKind.value) c.kind = next.value as typeof c.kind;
    c.bandHz = [...bandHz];
    if (chosen.value === "cone") [c.coverageHorizontalDeg, c.coverageVerticalDeg] = [horizontal, vertical];
  }
}
function act(job: () => unknown) {
  write();
  open.value = false;
  void job();
}
/** Sans mesure : les relevés de forme sont mis de côté, puisque la fiche doit parler seule. */
function fromSheet() {
  act(() => {
    data.value!.measurements = data.value!.measurements.map((m) => ({ ...m, predictionHz: null, axis: undefined }));
    return doc.makeBalloon();
  });
}
const measure = (mode: CaptureMode, coverage: Coverage) =>
  act(() => capture.openFor({ mode, coverage, symmetry: coverage === "axis" ? "none" : form.value.symmetry }));
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>Fabriquer un ballon</DialogTitle>
        <DialogDescription>Choisis ce dont tu pars. L'application complète le reste, et le ballon dit ce qu'il suppose.</DialogDescription>
      </DialogHeader>
      <div role="radiogroup" aria-label="Point de départ" class="flex flex-col gap-1.5">
        <button
          v-for="s in STARTS" :key="s.value" type="button" role="radio" :aria-checked="chosen === s.value"
          class="grid grid-cols-[9rem_1fr_1fr] items-baseline gap-3 rounded-lg border px-3 py-2 text-left text-xs hover:bg-accent"
          :class="chosen === s.value ? 'border-primary bg-accent' : 'border-border'" @click="chosen = s.value"
        >
          <span class="text-sm font-medium">{{ s.label }}</span>
          <span>{{ s.given }}</span>
          <span class="text-muted-foreground">{{ s.filled }}</span>
        </button>
      </div>

      <div class="flex flex-col gap-3 border-t pt-3 text-sm">
        <fieldset v-if="!fromFile" :disabled="readonly" class="grid grid-cols-2 items-end gap-2 empty:hidden">
          <template v-if="next === 'subwoofer' || next === 'pointSource'">
            <NumField v-model="form.bandHz[0]" label="Joue de" unit="Hz" :step="5" :min="10" :max="form.bandHz[1] - 1" />
            <NumField v-model="form.bandHz[1]" label="À" unit="Hz" :step="5" :min="form.bandHz[0] + 1" :max="24000" />
          </template>
          <template v-if="chosen === 'cone'">
            <NumField v-model="form.horizontal" label="Ouverture horizontale" unit="°" :step="5" :min="5" :max="360" />
            <NumField v-if="!guide" v-model="form.vertical" label="Ouverture verticale" unit="°" :step="5" :min="5" :max="360" />
          </template>
          <NumField
            v-if="needsMouth" v-model="form.mouth" label="Hauteur de bouche" unit="mm" :step="1" :min="0" :max="5000"
            tip="Un guide rayonne sur toute sa hauteur. De près, un ballon unique se tromperait : il est découpé en tranches de 6 cm."
          />
        </fieldset>
        <div v-if="chosen === 'cuts' || chosen === 'bench'" class="flex flex-col gap-1">
          <Label class="text-xs text-muted-foreground">Symétrie de l'enceinte : ce qu'on a le droit de recopier</Label>
          <Select v-model="form.symmetry">
            <SelectTrigger class="w-full" aria-label="Symétrie"><SelectValue /></SelectTrigger>
            <SelectContent><SelectItem v-for="s in SYMMETRIES" :key="s.value" :value="s.value">{{ s.label }}</SelectItem></SelectContent>
          </Select>
        </div>
        <p v-if="chosen === 'cone' && guide" class="text-xs text-muted-foreground">
          Sur un guide, la verticale vient de la hauteur de bouche et de la courbure du front.
        </p>
        <p v-if="chosen === 'bench'" class="text-xs text-muted-foreground">
          Aucun vrai banc n'est encore piloté : l'enceinte simulée permet de répéter toute la série, et le ballon obtenu est marqué comme simulé.
        </p>
        <p v-if="chosen === 'gll'" class="text-xs text-muted-foreground">
          Il donne la directivité mesurée, avec sa phase. La bande reste celle de la fiche, et le niveau maximal n'est pas repris.
        </p>
        <p v-if="changesKind && !locked && !fromFile" class="text-xs text-status-warn">
          La fiche devient celle {{ next === "subwoofer" ? "d'un sub" : "d'une point source" }}.
        </p>
        <p v-if="(chosen === 'omni' || chosen === 'cone') && shaped.length > 0" class="text-xs text-status-warn">
          La forme vient alors de la fiche : les relevés qui la donnaient sont mis de côté, pas effacés.
        </p>
        <p v-if="imported" class="text-xs text-status-warn">Il prendra la place du ballon importé « {{ data!.balloons!.source }} ».</p>
        <p v-if="missing && !fromFile" role="alert" class="text-xs text-destructive">{{ missing }}</p>

        <div class="flex flex-wrap justify-end gap-2">
          <template v-if="chosen === 'omni' || chosen === 'cone'">
            <Button variant="outline" :disabled="!!missing" @click="measure('files', 'axis')">Fichier de l'axe…</Button>
            <Button variant="outline" :disabled="!!missing" @click="measure('points', 'axis')">Mesurer l'axe</Button>
            <Button :disabled="!!missing" @click="fromSheet">Fabriquer sans mesure</Button>
          </template>
          <template v-else-if="chosen === 'cuts'">
            <Button variant="outline" :disabled="!!missing" @click="act(() => emit('folder'))">Dossier de fichiers…</Button>
            <Button variant="outline" :disabled="!!missing" @click="measure('points', 'cuts')">Mesurer à la main</Button>
            <Button :disabled="!!missing" @click="measure('bench', 'cuts')">Avec le Rototomatic</Button>
          </template>
          <Button v-else-if="chosen === 'bench'" :disabled="!!missing" @click="measure('bench', 'balloon')">Préparer la série</Button>
          <Button v-else-if="chosen === 'gll'" @click="act(doc.pickGll)">Choisir le GLL…</Button>
          <Button v-else @click="act(doc.importBalloons)">Choisir le fichier…</Button>
        </div>
      </div>
    </DialogContent>
  </Dialog>
  <GllDialog v-model:content="gll" :take="doc.takeGll" />
</template>
