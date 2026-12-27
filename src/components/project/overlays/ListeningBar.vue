<script setup lang="ts">
// Le mode écoute : le morceau, ce qu'on entend et à quel niveau. La place se choisit
// d'un clic dans la salle.
import { computed } from "vue";
import { Pause, Play } from "@lucide/vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger, SelectValue } from "@/components/ui/select";
import { decimal, formatDb } from "@/lib/format";
import { useProjectContext } from "../context";
import TimeBar from "./TimeBar.vue";

const { listening, prediction } = useProjectContext();
const { playing, loading, error, limited, placeDb, positionS, player, settings, output, sound, own, others, flat } = listening;
const { point, mic } = prediction;

const what = computed({
  get: () => (settings.original ? "original" : "place"),
  set: (v: "original" | "place") => (settings.original = v === "original"),
});
const device = computed({
  get: () => (output.value === "speakers" ? "speakers" : "headphones"),
  set: (v: "headphones" | "speakers") => (output.value = v),
});
const head = computed({
  get: () => (output.value === "sphere" ? "sphere" : "headphones"),
  set: (v: "headphones" | "sphere") => (output.value = v),
});
const place = computed(() => {
  if (!point.value) return "Clique dans la salle ou choisis un micro.";
  const [x, y] = point.value;
  const where = mic.value ? mic.value.name : `x ${decimal(x)} · y ${decimal(y)} m`;
  return placeDb.value !== null ? `${where} : ${formatDb(placeDb.value)} / moyenne public` : where;
});
</script>

<template>
  <div role="region" aria-label="Écoute" class="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-border bg-card px-3 py-2 text-xs">
    <div class="flex items-center gap-2">
      <Button size="sm" :disabled="!sound" :aria-label="playing && sound ? 'Pause' : 'Lecture'" @click="listening.toggle">
        <Pause v-if="playing && sound" /><Play v-else />
      </Button>
      <Select v-if="own.length + others.length > 0" :model-value="sound?.id" @update:model-value="listening.choose(String($event))">
        <SelectTrigger size="sm" class="w-56" aria-label="Morceau"><SelectValue placeholder="Choisir un morceau" /></SelectTrigger>
        <SelectContent>
          <SelectGroup v-if="own.length > 0">
            <SelectLabel>Dans le projet</SelectLabel>
            <SelectItem v-for="s in own" :key="s.id" :value="s.id">{{ s.name }}</SelectItem>
          </SelectGroup>
          <SelectGroup v-if="others.length > 0">
            <SelectLabel>Bibliothèque</SelectLabel>
            <SelectItem v-for="s in others" :key="s.id" :value="s.id">{{ s.name }}</SelectItem>
          </SelectGroup>
        </SelectContent>
      </Select>
      <Button size="sm" variant="outline" @click="listening.add">Ajouter des sons…</Button>
      <Button v-if="sound" size="sm" variant="ghost" @click="listening.removeFromProject(sound.id)">Retirer du projet</Button>
    </div>
    <SegmentedControl v-model="what" label="Ce qu'on entend" :options="[{ value: 'place', label: 'À cette place' }, { value: 'original', label: 'Son d\'origine' }]" />
    <span v-if="!settings.original" class="flex items-center">
      <SegmentedControl v-model="device" label="Sortie" :options="[{ value: 'headphones', label: 'Casque / Écouteurs' }, { value: 'speakers', label: 'Haut-parleurs' }]" />
      <InfoTip text="Casque / Écouteurs : le calcul ajoute l'effet de ta tête, un retard, une ombre et une couleur à chaque oreille. Coupe l'audio spatial du système, qui le ferait une seconde fois. Haut-parleurs : ta tête s'en charge déjà. Chaque source se place entre tes deux enceintes, supposées à 30° de chaque côté ; ce qui vient de plus loin reste collé à l'une d'elles." />
    </span>
    <span v-if="!settings.original && device === 'headphones'" class="flex items-center">
      <SegmentedControl v-model="head" label="Tête" :options="[{ value: 'headphones', label: 'Tête mesurée' }, { value: 'sphere', label: 'Sphère' }]" />
      <InfoTip text="Tête mesurée : le mannequin KU100 de l'université de York (SADIE II). Le pavillon y colore autrement l'avant, l'arrière et le haut. Ce n'est pas ta tête : l'avant et l'arrière peuvent encore se confondre. Sphère : l'ancien calcul, au même niveau, pour comparer." />
    </span>
    <span class="flex items-center gap-1.5">
      <Checkbox id="listening-leveled" v-model="settings.leveled" /><Label for="listening-leveled" class="text-xs">À niveau égal</Label>
      <InfoTip text="Sans cette case, une place plus faible s'entend plus faible. Avec, toutes sortent au même niveau, pour ne comparer que le timbre." />
    </span>
    <label class="flex items-center gap-2">
      Volume
      <input v-model.number="settings.volumeDb" type="range" min="-48" max="0" step="1" class="w-28 accent-primary" />
      <span class="w-12 tabular-nums text-muted-foreground">{{ formatDb(settings.volumeDb).replace(",0", "") }}</span>
    </label>
    <span class="flex items-center tabular-nums text-muted-foreground" role="status">
      {{ loading ? "Lecture du fichier…" : place }}
      <InfoTip text="Ce qu'on entend à cette place, chaque source recevant L et R selon son matriçage. Tu regardes vers la scène : ce qui est à ta droite s'entend à droite. Mêmes limites que la carte : ni réflexion, ni réponse propre de l'enceinte. En plus de la carte, on entend l'interférence et les retards entre les grappes à toutes les fréquences, pas seulement dans le grave." />
    </span>
    <span v-if="flat" class="text-muted-foreground">Toutes les sources sont en mono : donne L ou R à chacune dans ses réglages.</span>
    <span v-if="limited" role="alert" class="font-medium text-status-alarm">Trop fort, niveau limité : baisse le volume</span>
    <Button size="sm" variant="outline" class="ml-auto" @click="listening.stop">Quitter l'écoute</Button>
    <TimeBar v-if="sound" :key="sound.id" :position-s="positionS" :duration-s="sound.durationS" :disabled="loading || player === null" @seek="listening.seek" />
    <p v-if="error" role="alert" class="w-full wrap-anywhere text-destructive">{{ error }}</p>
  </div>
</template>
