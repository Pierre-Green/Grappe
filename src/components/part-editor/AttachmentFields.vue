<script setup lang="ts">
// L'attache du haut et du bas. Deux pièces se montent si les deux noms se répondent.
import { computed, useId } from "vue";
import OptionalField from "@/components/common/OptionalField.vue";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import type { Attachments } from "@/lib/types";
import { useBumperModelsStore, useSpeakerModelsStore } from "@/stores/library";

const { part } = defineProps<{ part: { attachments?: Attachments } }>();
const id = useId();
const [speakers, bumpers] = [useSpeakerModelsStore(), useBumperModelsStore()];
const known = computed(() => {
  const all = [...speakers.items, ...bumpers.items].flatMap((p) => [p.attachments?.top, p.attachments?.bottom]);
  return [...new Set(all.filter((n): n is string => !!n))].sort();
});
function change(fields: Partial<Attachments>) {
  part.attachments = { top: null, bottom: null, flown: true, stacked: true, ...part.attachments, ...fields };
}
const max = computed({
  get: () => part.attachments?.maxSpeakersBelow,
  set: (n) => change({ maxSpeakersBelow: n ?? undefined }),
});
</script>

<template>
  <div class="flex flex-col gap-3">
    <div class="grid grid-cols-2 gap-2">
      <div v-for="[side, label] in [['top', 'En haut'], ['bottom', 'En bas']] as const" :key="side" class="flex flex-col gap-1">
        <Label :for="`${id}-${side}`" class="text-xs text-muted-foreground">{{ label }}</Label>
        <Input
          :id="`${id}-${side}`" :model-value="part.attachments?.[side] ?? ''" :list="`${id}-known`" placeholder="Rien"
          @change="change({ [side]: ($event.target as HTMLInputElement).value.trim() || null })"
        />
      </div>
      <datalist :id="`${id}-known`"><option v-for="n in known" :key="n" :value="n" /></datalist>
    </div>
    <div v-if="part.attachments" class="flex gap-4 text-xs">
      <label v-for="[way, label] in [['flown', 'En vol'], ['stacked', 'En stack']] as const" :key="way" class="flex items-center gap-2">
        <Checkbox :model-value="part.attachments[way]" @update:model-value="change({ [way]: $event === true })" />{{ label }}
      </label>
    </div>
    <OptionalField
      v-if="part.attachments" v-model="max" label="Enceintes en dessous, au plus" empty="Pas de limite" :min="0" :max="100"
      tip="Limite donnée par le constructeur pour cette pièce, en vol. Sans limite, seul le calcul des charges décide."
    />
  </div>
</template>
