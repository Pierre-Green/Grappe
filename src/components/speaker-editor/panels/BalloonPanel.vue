<script setup lang="ts">
// Les ballons complexes de l'enceinte : ce que la prédiction en lit, d'où ils viennent, et
// la version qui joue.
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useSpeakerEditor } from "../context";
import { band } from "../labels";
import { DISTANCES } from "../useAcoustics";
import BalloonLegend from "./BalloonLegend.vue";
import LayerRow from "./LayerRow.vue";

const emit = defineEmits<{ start: [] }>();
const { document: doc, acoustics } = useSpeakerEditor();
const { data, layers } = doc;
const { loaded, distance, computing } = acoustics;
</script>

<template>
  <div v-if="data?.balloons" class="flex flex-col gap-4 text-sm">
    <h2 class="font-semibold">Ballons</h2>
    <p v-if="data.balloons.synthetic" class="rounded-md border border-border bg-muted p-2 text-xs">
      Données d'exemple ou simulées : ce ballon ne décrit pas le vrai matériel.
    </p>
    <div class="flex flex-col gap-1.5">
      <span class="text-xs text-muted-foreground">Vu à</span>
      <SegmentedControl v-model="distance" label="Distance" :options="DISTANCES" />
      <p class="text-xs text-muted-foreground" aria-live="polite">
        {{ computing ? "Calcul du ballon…" : "C'est ce que lit la prédiction. Le ballon d'un guide part de toute sa hauteur : de près, sa forme n'est pas celle qu'il a de loin." }}
      </p>
    </div>
    <div class="-mx-2">
      <LayerRow v-model:shown="layers.balloon" name="Ballon" @select="layers.balloon = !layers.balloon" />
    </div>
    <BalloonLegend v-if="loaded && layers.balloon" />
    <div v-if="data.balloons.variants.length > 0" class="flex flex-col gap-1">
      <Label class="text-xs text-muted-foreground">Version</Label>
      <Select v-model="data.balloons.variant">
        <SelectTrigger class="w-full" aria-label="Version"><SelectValue /></SelectTrigger>
        <SelectContent><SelectItem v-for="v in data.balloons.variants" :key="v" :value="v">{{ v }}</SelectItem></SelectContent>
      </Select>
    </div>
    <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 tabular-nums">
      <dt class="text-muted-foreground">Bande</dt><dd>{{ band(data.balloons.bandHz) }}</dd>
      <dt class="text-muted-foreground">Source</dt><dd class="truncate" :title="data.balloons.source">{{ data.balloons.source }}</dd>
    </dl>
    <section v-if="loaded?.shape.notes?.length" class="flex flex-col gap-1.5">
      <h3 class="text-xs font-medium">Ce qui est mesuré, ce qui est supposé</h3>
      <ul class="flex list-disc flex-col gap-1 pl-4 text-xs text-muted-foreground">
        <li v-for="n in loaded.shape.notes" :key="n">{{ n }}</li>
      </ul>
    </section>
    <p v-if="data.balloons.madeFrom" class="text-xs text-muted-foreground">
      Fabriqué par l'application à partir de la fiche et des relevés. Si tu les changes, les projets qui prennent la nouvelle version le
      refont tout seuls.
    </p>
    <p v-else class="text-xs text-muted-foreground">
      La prédiction s'en sert là où ils sont mesurés ; ailleurs, un ballon fabriqué d'après la fiche et les relevés prend le relais.
      L'enceinte reste supposée réglée à plat dans l'axe.
    </p>
    <div class="flex flex-wrap gap-2">
      <Button size="sm" variant="outline" :disabled="doc.readingBalloons.value" @click="doc.makeBalloon">
        {{ data.balloons.madeFrom ? "Refabriquer" : "Revenir au ballon fabriqué" }}
      </Button>
      <Button size="sm" :disabled="doc.readingBalloons.value" @click="emit('start')">
        {{ doc.readingBalloons.value ? "Un instant…" : "Fabriquer un ballon…" }}
      </Button>
    </div>
  </div>
</template>
