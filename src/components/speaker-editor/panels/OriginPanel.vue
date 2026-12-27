<script setup lang="ts">
import { computed } from "vue";
import NumField from "@/components/common/NumField.vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useSpeakerEditor } from "../context";
import { plural } from "../labels";

const { document: doc } = useSpeakerEditor();
const { origin, data } = doc;
const AXES = ["x avant", "y gauche", "z haut"];
const used = computed(() => (origin.value ? doc.setsFrom(origin.value.id) : 0));
const first = computed(() => data.value?.origins[0].id === origin.value?.id);
</script>

<template>
  <div v-if="origin" class="flex flex-col gap-4 text-sm">
    <h2 class="font-semibold">Origine acoustique</h2>
    <div class="flex flex-col gap-1">
      <Label for="origin-name" class="text-xs text-muted-foreground">Nom</Label>
      <Input id="origin-name" v-model="origin.name" />
    </div>
    <fieldset class="grid grid-cols-3 gap-2">
      <legend class="mb-1.5 text-xs font-medium">Position depuis le centre de la caisse</legend>
      <NumField v-for="(a, i) in AXES" :key="a" v-model="origin.positionMm[i]" :label="a" unit="mm" :step="1" :min="-10000" :max="10000" />
    </fieldset>
    <fieldset class="grid grid-cols-2 gap-2">
      <legend class="mb-1.5 text-xs font-medium">Direction de l'axe</legend>
      <NumField v-model="origin.azimuthDeg" label="Vers la gauche" unit="°" :step="1" :min="-180" :max="180" />
      <NumField v-model="origin.elevationDeg" label="Vers le haut" unit="°" :step="1" :min="-90" :max="90" />
    </fieldset>
    <p class="text-xs text-muted-foreground">
      {{ used > 0 ? `${plural(used, "relevé")} depuis ce point. Le déplacer les emporte avec lui.` : "Aucun relevé depuis ce point." }}
    </p>
    <Button v-if="!first" size="sm" variant="ghost" class="self-start" :disabled="used > 0" @click="doc.removeOrigin(origin.id)">Retirer</Button>
  </div>
</template>
