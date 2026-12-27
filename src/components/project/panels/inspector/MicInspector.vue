<script setup lang="ts">
// Un micro : une place fixe où lire la réponse et écouter.
import { computed } from "vue";
import { HeadphonesIcon } from "@lucide/vue";
import NumField from "@/components/common/NumField.vue";
import { Button } from "@/components/ui/button";
import { decimal } from "@/lib/format";
import { footingAt, isOn } from "@/lib/surfaces";
import type { Mic } from "@/lib/types";
import { useProjectContext } from "../../context";
import ObjectHeader from "./ObjectHeader.vue";

const props = defineProps<{ mic: Mic }>();
const { project, prediction, listening } = useProjectContext();
const under = computed(() => footingAt(project.scene.value?.surfaces ?? [], [props.mic.x, props.mic.y, props.mic.z]));
const on = computed(() => isOn(under.value, props.mic.z));
const atEar = computed(() => !!under.value && Math.abs(under.value.ear - props.mic.z) < 0.01);
const read = computed(() => prediction.mic.value?.id === props.mic.id);
function listen() {
  prediction.probeMic(props.mic.id);
  listening.start();
}
</script>

<template>
  <ObjectHeader v-model="mic.name" :target="{ kind: 'mic', id: mic.id }" />
  <div class="grid grid-cols-2 gap-2">
    <NumField v-model="mic.x" label="Avant" unit="m" />
    <NumField v-model="mic.y" label="Gauche" unit="m" />
    <NumField v-model="mic.z" label="Altitude" unit="m" :step="0.1" :min="0" />
  </div>
  <p class="text-xs text-muted-foreground">
    <template v-if="!under">Hors du public : la courbe s'affiche sans target.</template>
    <template v-else-if="on">Sur « {{ under.surface.name }} », à {{ decimal(mic.z - under.floor, 2) }} m au-dessus.</template>
    <template v-else>Trop loin de la hauteur d'écoute de « {{ under.surface.name }} » : la courbe s'affiche sans target.</template>
  </p>
  <div class="flex flex-wrap gap-1.5">
    <Button v-if="under && !atEar" size="xs" variant="outline" @click="mic.z = Math.round(under.ear * 100) / 100">Mettre à hauteur d'oreille</Button>
    <Button v-if="!read" size="xs" variant="outline" @click="prediction.probeMic(mic.id)">Voir la réponse</Button>
    <Button size="xs" variant="outline" @click="listen"><HeadphonesIcon />Écouter ici</Button>
  </div>
</template>
