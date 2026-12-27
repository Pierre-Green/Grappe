<script setup lang="ts">
import { computed } from "vue";
import { Button } from "@/components/ui/button";
import { useSpeakerEditor } from "../context";
import { band, count } from "../labels";
import BalloonLegend from "./BalloonLegend.vue";
import LayerRow from "./LayerRow.vue";
import SetFields from "./SetFields.vue";

const { document: doc, acoustics } = useSpeakerEditor();
const { data, set, layers, refused, readingBalloons } = doc;
const { loaded } = acoustics;
/** Celui du dossier, pour que les champs l'écrivent. */
const index = computed(() => data.value!.measurements.findIndex((m) => m.id === set.value?.id));
const hasBalloon = computed(() => (loaded.value?.shape.triangles.length ?? 0) > 0);
</script>

<template>
  <div v-if="set" class="flex flex-col gap-4 text-sm">
    <h2 class="font-semibold">Relevé</h2>
    <p v-if="readingBalloons" role="status" class="rounded-lg bg-muted p-3 text-xs">Fabrication du ballon…</p>
    <p v-else-if="refused?.setId === set.id" role="alert" class="text-xs text-destructive">
      Le relevé est enregistré, mais il ne donne pas de ballon : {{ refused.reason }}. Le ballon d'avant reste en place.
    </p>
    <p v-if="set.simulated" class="rounded-lg bg-muted p-3 text-xs">Relevé de l'enceinte simulée : il ne décrit aucun matériel réel.</p>
    <SetFields
      v-model="data!.measurements[index]" :axis="!!set.axis" :band-hz="set.bandHz" :axis-only="set.positions === 1"
      @update:axis="doc.useAxis(set.id, $event)"
    />
    <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 tabular-nums">
      <dt class="text-muted-foreground">Positions</dt><dd>{{ count(set.positions) }}</dd>
      <dt class="text-muted-foreground">Bande</dt><dd>{{ band(set.bandHz) }}</dd>
      <dt class="text-muted-foreground">Phase</dt><dd>{{ set.hasPhase ? "Oui" : "Non" }}</dd>
      <dt class="text-muted-foreground">Source</dt><dd class="truncate" :title="set.source">{{ set.source }}</dd>
    </dl>
    <div class="-mx-2">
      <LayerRow v-model:shown="layers.balloon" :name="hasBalloon ? 'Ballon' : 'Coupes en 3D'" @select="layers.balloon = !layers.balloon" />
      <LayerRow v-model:shown="layers.microphones" name="Positions du micro" @select="layers.microphones = !layers.microphones" />
    </div>
    <BalloonLegend v-if="hasBalloon && layers.balloon" />
    <Button size="sm" variant="ghost" class="self-start" @click="doc.removeSet(set.id)">Retirer</Button>
  </div>
</template>
