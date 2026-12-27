<script setup lang="ts">
// Les FIR de la source choisie, grappe ou enceinte seule : l'atténuation de chaque boîte
// par bande.
import { computed, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { formatDb, formatHz } from "@/lib/format";
import type { PlacedArray, PlacedCabinet } from "@/lib/types";
import { useProjectContext } from "../../context";

const props = defineProps<{ source: PlacedArray | PlacedCabinet }>();
const { project, prediction } = useProjectContext();
const { scene, selection, layers } = project;
const { autofilter, autofilterError } = prediction;

const shown = computed(() => {
  const r = autofilter.value;
  const gains = r?.filters.arrays.find((a) => a.arrayId === props.source.id)?.gainsDb;
  if (!r || !gains) return null;
  const bands = r.filters.bandsHz.map((f, i) => ({ f, i })).filter((b) => b.f > r.startHz);
  return { bands, rows: gains.map((g) => bands.map((b) => g[b.i])) };
});
const alone = computed(() => !("clusterId" in props.source));
/** Rien d'autre n'est réglé, et aucune target ne donne de timbre : les filtres restent plats. */
const nothingToEven = computed(() => alone.value && autofilter.value?.filters.arrays.length === 1 && !autofilter.value.target);
const boxName = (box: number) => (alone.value ? "" : `Boîte ${box + 1}, `);
const cell = ref<{ box: number; band: number } | null>(null);
watch(shown, () => (cell.value = null));
const reading = computed(() => {
  const [c, s] = [cell.value, shown.value];
  return c && s ? `${boxName(c.box)}${formatHz(s.bands[c.band].f)} : ${formatDb(s.rows[c.box][c.band])}` : null;
});
const strength = (db: number) => Math.min(100, (-db / Math.max(1, scene.value?.autofilter.maxAttenuationDb ?? 6)) * 100);
</script>

<template>
  <div v-if="scene" class="flex flex-col gap-2">
    <div v-if="!scene.autofilter.enabled" class="flex flex-col items-start gap-2 text-xs text-muted-foreground">
      <p>L'autofilter est désactivé : aucune enceinte n'est filtrée.</p>
      <Button size="xs" variant="outline" @click="scene.autofilter.enabled = true">Activer pour tout le projet</Button>
    </div>
    <p v-else-if="autofilterError" role="alert" class="text-xs text-destructive">{{ autofilterError }}</p>
    <p v-else-if="layers.is('muted', source.id)" class="text-xs text-muted-foreground">{{ alone ? "Cette enceinte" : "Cette grappe" }} est hors de l'acoustique : elle n'est pas filtrée.</p>
    <p v-else-if="!autofilter" class="text-xs text-muted-foreground">Calcul des filtres…</p>
    <p v-else-if="!shown" class="text-xs text-muted-foreground">Aucun filtre pour {{ alone ? "cette enceinte" : "cette grappe" }}.</p>
    <template v-else>
      <div class="flex items-center justify-between text-xs">
        <span class="font-medium">{{ alone ? "Atténuation par bande" : "Atténuation par boîte, la 1 en haut" }}</span>
        <span class="text-muted-foreground tabular-nums">{{ reading }}</span>
      </div>
      <div
        class="grid gap-px"
        :style="{ gridTemplateColumns: `1.25rem repeat(${shown.bands.length}, 1fr)` }"
        @pointerleave="cell = null"
      >
        <template v-for="(row, box) in shown.rows" :key="box">
          <span class="text-[10px] text-muted-foreground tabular-nums">{{ alone ? "" : box + 1 }}</span>
          <span
            v-for="(db, band) in row"
            :key="band"
            class="h-3.5 rounded-[2px] bg-muted"
            :aria-label="`${boxName(box)}${formatHz(shown.bands[band].f)} : ${formatDb(db)}`"
            @pointerenter="cell = { box, band }"
          >
            <span class="block size-full rounded-[2px] bg-primary" :style="{ opacity: strength(db) / 100 }" />
          </span>
        </template>
      </div>
      <div class="flex justify-between pl-5 text-[10px] text-muted-foreground">
        <span>{{ formatHz(shown.bands[0].f) }}</span>
        <span>estompé : 0 dB, plein : −{{ scene.autofilter.maxAttenuationDb }} dB</span>
        <span>{{ formatHz(shown.bands[shown.bands.length - 1].f) }}</span>
      </div>
      <p v-if="nothingToEven" class="text-xs text-muted-foreground">
        Rien à régler : cette enceinte est la seule filtrée, et un filtre baisse toutes les places pareil. Choisis une
        target dans les réglages du projet pour régler son timbre, ou ajoute une autre enceinte à équilibrer avec elle.
      </p>
      <p v-else-if="autofilter?.timbre" class="text-xs text-muted-foreground">
        Le timbre de la target s'ajoute à ces atténuations, dans les réglages du projet et dans les FIR exportés.
      </p>
    </template>
    <Button v-if="scene.autofilter.enabled" size="xs" variant="outline" class="self-start" @click="selection = null">
      Réglages de l'autofilter, communs au projet
    </Button>
  </div>
</template>
