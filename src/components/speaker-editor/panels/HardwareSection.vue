<script setup lang="ts">
// Goupilles et tôles de l'enceinte. Tant qu'il en manque une, la fiche ne dit rien et les
// charges restent non vérifiées : rien n'est proposé à la place de l'auteur.
import { reactive, watch } from "vue";
import NumField from "@/components/common/NumField.vue";
import FormSection from "@/components/part-editor/FormSection.vue";
import type { RiggingHardware, SpeakerModel } from "@/lib/types";

const { speaker } = defineProps<{ speaker: SpeakerModel; readonly?: boolean }>();

type Draft = { pin: Partial<RiggingHardware["pin"]>; plate: Partial<RiggingHardware["plate"]> };
const draft = reactive<Draft>({ pin: {}, plate: {} });
watch([() => speaker.id, () => speaker.hardware], ([, h]) => Object.assign(draft, { pin: { ...h?.pin }, plate: { ...h?.plate } }), { immediate: true, deep: true });

function set<K extends keyof Draft>(part: K, key: keyof Draft[K], value: number) {
  Object.assign(draft[part], { [key]: value });
  const { diameter, ultimate, netSection } = draft.pin;
  const { flankThickness, barThickness, ultimate: plateUltimate } = draft.plate;
  if (diameter === undefined || ultimate === undefined || netSection === undefined) return;
  if (flankThickness === undefined || barThickness === undefined || plateUltimate === undefined) return;
  speaker.hardware = { pin: { diameter, ultimate, netSection }, plate: { flankThickness, barThickness, ultimate: plateUltimate } };
}
</script>

<template>
  <FormSection title="Goupilles et tôles" tip="Elles servent à vérifier chaque assemblage. Entre deux modèles différents, le plus défavorable des deux compte." :disabled="readonly">
    <p v-if="!speaker.hardware" role="status" class="rounded-md border border-status-warn/50 bg-status-warn/10 p-2 text-xs">
      Il manque des valeurs : les charges de cette enceinte restent non vérifiées tant que les six ne sont pas données.
    </p>
    <div class="grid grid-cols-2 gap-2">
      <NumField :model-value="draft.pin.diameter" label="Ø des goupilles" unit="mm" :step="0.5" :min="1" :max="200" @update:model-value="set('pin', 'diameter', $event)" />
      <NumField :model-value="draft.pin.ultimate" label="fu des goupilles" unit="MPa" :step="5" :min="1" :max="3000" @update:model-value="set('pin', 'ultimate', $event)" />
      <NumField :model-value="draft.pin.netSection" label="Section nette" :step="0.01" :min="0.01" :max="1" tip="Part de la section qui reste une fois l'alésage du plongeur retiré : 1 pour une goupille pleine." @update:model-value="set('pin', 'netSection', $event)" />
      <span />
      <NumField :model-value="draft.plate.flankThickness" label="Épaisseur d'un flanc" unit="mm" :step="0.5" :min="0.5" :max="200" @update:model-value="set('plate', 'flankThickness', $event)" />
      <NumField :model-value="draft.plate.barThickness" label="Pièce entre les flancs" unit="mm" :step="0.5" :min="0.5" :max="200" tip="Épaisseur de la barre arrière ou de la bielle, prise entre les deux flancs." @update:model-value="set('plate', 'barThickness', $event)" />
      <NumField :model-value="draft.plate.ultimate" label="fu des tôles" unit="MPa" :step="5" :min="1" :max="3000" @update:model-value="set('plate', 'ultimate', $event)" />
    </div>
  </FormSection>
</template>
