<script setup lang="ts">
// La caisse : son nom, ses cotes, sa masse.
import NumField from "@/components/common/NumField.vue";
import NameFields from "@/components/part-editor/NameFields.vue";
import { useSpeakerEditor } from "../context";

const { speaker, cabinet, readonly } = useSpeakerEditor().document;
</script>

<template>
  <fieldset :disabled="readonly" class="flex flex-col gap-4 text-sm">
    <template v-if="cabinet">
      <NameFields :part="cabinet" branded />
      <h2 class="font-semibold">Caisse</h2>
      <div class="grid grid-cols-2 gap-2">
        <NumField v-model="cabinet.width" label="Largeur" unit="mm" :step="10" :min="50" :max="5000" />
        <NumField v-model="cabinet.height" label="Hauteur" unit="mm" :step="10" :min="50" :max="5000" />
        <NumField v-model="cabinet.depth" label="Profondeur" unit="mm" :step="10" :min="50" :max="5000" />
        <NumField v-model="cabinet.massKg" label="Masse" unit="kg" :step="1" :min="0" :max="2000" />
      </div>
    </template>
    <template v-else-if="speaker">
      <NameFields :part="speaker" branded tagged />
      <h2 class="font-semibold">Caisse</h2>
      <div class="grid grid-cols-2 gap-2">
        <NumField v-model="speaker.width" label="Largeur" unit="mm" :step="1" :min="50" :max="5000" tip="Pour la 3D seulement : la statique se calcule dans le plan des flancs." />
        <NumField v-model="speaker.height" label="Hauteur" unit="mm" :step="1" :min="50" :max="5000" />
        <NumField v-model="speaker.depth" label="Profondeur" unit="mm" :step="1" :min="50" :max="5000" />
        <NumField v-model="speaker.totalVerticalAngle" label="Dièdre" unit="°" :step="0.5" :min="0" :max="90" tip="Angle total entre faces haute et basse de l'enceinte." />
        <NumField v-model="speaker.massKg" label="Masse" unit="kg" :step="0.1" :min="0.1" :max="2000" />
        <NumField v-model="speaker.rearFaceX" label="Face arrière, x" unit="mm" :step="1" :min="-5000" :max="5000" tip="Abscisse de la face arrière du caisson : le bord arrière de la barre ne doit pas la franchir." />
      </div>
      <h2 class="font-semibold">Centre de gravité</h2>
      <div class="grid grid-cols-2 gap-2">
        <NumField v-model="speaker.cg[0]" label="x" unit="mm" :step="0.1" :min="-5000" :max="5000" />
        <NumField v-model="speaker.cg[1]" label="y" unit="mm" :step="0.1" :min="-5000" :max="5000" />
      </div>
      <p class="text-xs text-muted-foreground">
        Repère de la fiche, le même pour tous les trous : origine au centre de la caisse, x vers l'arrière, y vers le haut.
      </p>
    </template>
  </fieldset>
</template>
