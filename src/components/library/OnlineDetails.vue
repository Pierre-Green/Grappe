<script setup lang="ts">
// Ce que contient un GLL ou une graine en ligne, avant de le télécharger.
import { computed } from "vue";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { decimal, formatHz, formatKg } from "@/lib/format";
import { SOURCE_KINDS } from "@/lib/sources";
import type { GllModel, OnlineFile } from "@/lib/types";
import OnlineSourceBadge from "./OnlineSourceBadge.vue";
import { SOURCES } from "./onlineSources";

const props = defineProps<{ file: OnlineFile; facts: string[] }>();
const MEASURED =
  "Cotes : largeur, hauteur, profondeur. Bande et ouvertures à −6 dB, mesurées sur le ballon ; les ouvertures sont une moyenne de 1 à 8 kHz, elles peuvent s'écarter de celles qu'annonce le constructeur.";
const SHEET = "Cotes : largeur, hauteur, profondeur. Bande et ouvertures sont celles de la fiche.";

const kinds = computed(() =>
  SOURCE_KINDS.map((k) => ({ ...k, models: props.file.models.filter((m) => m.kind === k.kind) })).filter((k) => k.models.length > 0),
);
const kg = (v: number) => (v < 10 ? `${decimal(v)} kg` : formatKg(v));
/** « 17,4 kHz » n'apprend rien de plus que « 17 kHz ». */
const hz = (v: number) => formatHz(v < 1000 ? Math.round(v) : v < 10000 ? Math.round(v / 100) * 100 : Math.round(v / 1000) * 1000);
const degrees = ([low, high]: [number, number]) => (low === high ? `${low}°` : `${low} à ${high}°`);
function aperture({ horizontalDeg: h, verticalDeg: v }: GllModel) {
  return [h && `${degrees(h)} en horizontal`, v && `${degrees(v)} en vertical`].filter(Boolean).join(", ");
}
</script>

<template>
  <div class="flex flex-col gap-4 text-sm">
    <header>
      <h3 class="text-base font-semibold wrap-anywhere">{{ file.name }}</h3>
      <p class="mt-1 mb-1.5 flex items-center gap-1 text-xs"><OnlineSourceBadge :source="file.source" />{{ SOURCES[file.source].detail }}</p>
      <p v-for="f in facts" :key="f" class="text-xs wrap-anywhere text-muted-foreground">{{ f }}</p>
    </header>
    <p v-if="file.models.length === 0 && file.source === 'gll'" class="text-xs text-muted-foreground">Le contenu de ce fichier n'est pas décrit. Télécharge-le pour le voir.</p>
    <section v-for="k in kinds" :key="k.kind" :aria-label="k.plural">
      <h4 class="mb-1 text-xs font-medium text-muted-foreground">{{ k.models.length > 1 || k.kind === "cca" ? k.plural : k.plural.slice(0, -1) }}</h4>
      <ul class="divide-y divide-border rounded-lg border border-border">
        <li v-for="m in k.models" :key="m.name" class="px-3 py-2">
          <p class="flex items-baseline justify-between gap-2">
            <span class="font-medium wrap-anywhere">{{ m.name }}</span>
            <span v-if="m.versions > 1" class="shrink-0 text-xs text-muted-foreground">{{ m.versions }} versions</span>
          </p>
          <p v-if="m.sizeMm" class="text-xs text-muted-foreground tabular-nums">{{ m.sizeMm.join(" × ") }} mm<template v-if="m.massKg">, {{ kg(m.massKg) }}</template></p>
          <p class="text-xs text-muted-foreground tabular-nums">{{ hz(m.bandHz[0]) }} à {{ hz(m.bandHz[1]) }}</p>
          <p v-if="aperture(m)" class="text-xs text-muted-foreground tabular-nums">{{ aperture(m) }}</p>
        </li>
      </ul>
    </section>
    <p v-if="file.models.length > 0" class="flex items-center gap-1 text-xs text-muted-foreground">
      Valeurs lues dans le fichier
      <InfoTip :text="file.source === 'gll' ? MEASURED : SHEET" />
    </p>
  </div>
</template>
