<script setup lang="ts">
// Échelle de couleurs de la carte, et les réglages qui la définissent : bande,
// référence, paliers, grille.
import { useMediaQuery } from "@vueuse/core";
import { computed } from "vue";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { formatHz } from "@/lib/format";
import { sideOf } from "@/lib/matrix";
import type { Phase } from "@/lib/types";
import { BANDS_HZ } from "../composables/usePrediction";
import { useProjectContext } from "../context";
import { scaleColors, scaleLabels } from "../viewer/levelScale";

const { project, prediction } = useProjectContext();
const { scene } = project;
const { display, againstTarget, result } = prediction;
const hasTarget = computed(() => !!result.value?.surfaces.some((s) => s.target));

interface Setting {
  label: string;
  value: string;
  options: { value: string; label: string }[];
  tip?: string;
  set: (value: string) => void;
}
const setting = (label: string, value: number, values: number[], format: (v: number) => string, set: (v: number) => void): Setting => ({
  label, value: String(value), options: values.map((v) => ({ value: String(v), label: format(v) })), set: (v) => set(Number(v)),
});
/** Ce que montre la carte, au-dessus des couleurs. */
const shown = computed<Setting[]>(() => [
  setting("Bande", display.bandHz, BANDS_HZ, (hz) => (hz === 0 ? "Large bande" : formatHz(hz)), (v) => (display.bandHz = v)),
  {
    label: "Écart à", value: againstTarget.value ? "target" : "mean",
    // Sans target calculée, il n'y a que la moyenne : rien à choisir.
    options: [...(hasTarget.value ? [{ value: "target", label: "la target" }] : []), { value: "mean", label: "la moyenne" }],
    set: (v) => (display.versusTarget = v === "target"),
  },
  {
    label: "Phase", value: scene.value?.phase ?? "real",
    options: [{ value: "real", label: "réelle" }, { value: "sides", label: "idéale sauf L/R" }, { value: "ideal", label: "idéale partout" }],
    tip: "Idéale : tes sources sont calées pour toi, sans tenir compte de leurs retards ni de leurs polarités. « Sauf L/R » cale ensemble ce qui joue le même canal, subs mono compris, et garde le vrai écart entre gauche et droite : l'image stéréo reste. « Partout » cale aussi la gauche avec la droite. Le côté de chaque source vient de son matriçage. C'est le meilleur cas : sur place, on n'aligne qu'un endroit à la fois.",
    set: (v) => scene.value && (scene.value.phase = v as Phase),
  },
]);
/** Sa finesse, en dessous. */
const fineness = computed<Setting[]>(() => [
  setting("Paliers", display.stepDb, [1, 2, 3, 6], (v) => `${v} dB`, (v) => (display.stepDb = v)),
  setting("Grille", display.spacingM, [1, 0.5, 0.25], (v) => `${String(v).replace(".", ",")} m`, (v) => (display.spacingM = v)),
]);
/** Sans deux côtés différents, « sauf L/R » cale tout : l'image disparaît sans qu'on sache pourquoi. */
const sideless = computed(() => {
  const s = scene.value;
  if (s?.phase !== "sides") return false;
  const sides = [...s.arrays, ...s.cabinets].filter((one) => one.enabled).map((one) => sideOf(one.matrix));
  return new Set(sides.filter((side) => side !== null)).size < 2;
});
/** Murs et coupe n'ont pas de target : ils gardent la moyenne du public. */
const mixed = computed(
  () => againstTarget.value && (!!result.value?.slice || !!result.value?.surfaces.some((s) => !s.target)),
);
const dark = useMediaQuery("(prefers-color-scheme: dark)");
// Du plus fort au plus faible, comme une échelle verticale se lit.
const steps = computed(() => {
  const labels = scaleLabels(display.stepDb);
  return scaleColors(dark.value).map((color, i) => ({ color, label: labels[i] })).reverse();
});
</script>

<template>
  <div class="flex w-44 flex-col gap-2 rounded-lg border border-border bg-card/95 p-2 text-xs">
    <template v-for="(group, i) in [shown, fineness]" :key="i">
      <div v-if="i === 1" class="border-y border-border px-1 py-2.5">
        <div class="flex gap-2.5">
          <div class="flex w-3 flex-col overflow-hidden rounded-sm">
            <span v-for="s in steps" :key="s.label" class="h-4" :style="{ background: s.color }" />
          </div>
          <div class="flex flex-col tabular-nums">
            <span v-for="s in steps" :key="s.label" class="h-4 leading-4">{{ s.label }}{{ s.label === "0" ? " dB" : "" }}</span>
          </div>
        </div>
        <p v-if="mixed" class="mt-2 text-muted-foreground">Murs et coupe : écart à la moyenne du public</p>
      </div>
      <div class="flex flex-col">
        <div v-for="s in group" :key="s.label" class="flex items-center justify-between pl-1">
          <span class="flex items-center text-muted-foreground">{{ s.label }}<InfoTip v-if="s.tip" :text="s.tip" /></span>
          <span v-if="s.options.length === 1" class="px-2 py-1 font-medium">{{ s.options[0].label }}</span>
          <Select v-else :model-value="s.value" @update:model-value="s.set(String($event))">
            <SelectTrigger
              size="sm" :aria-label="s.label"
              class="gap-1 border-transparent pr-1 pl-2 text-xs font-medium hover:bg-accent data-[size=sm]:h-6 dark:bg-transparent dark:hover:bg-accent [&_svg:not([class*=size-])]:size-3"
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-for="o in s.options" :key="o.value" :value="o.value">{{ o.label }}</SelectItem>
            </SelectContent>
          </Select>
        </div>
        <p v-if="i === 0 && sideless" class="mt-1 px-1 text-status-warn">
          Pas de gauche et de droite : tout est calé ensemble. Matrice une source en L et une en R pour garder l'image.
        </p>
      </div>
    </template>
  </div>
</template>
