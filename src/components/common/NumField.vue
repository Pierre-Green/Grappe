<script setup lang="ts">
// Champ numérique : ne transmet que des nombres valides, pour qu'un champ vidé
// pendant la frappe n'envoie jamais une chaîne au calcul.
import { useId } from "vue";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

const props = defineProps<{
  label: string;
  unit?: string;
  /** Absent : une valeur que personne n'a encore donnée. */
  modelValue?: number;
  step?: number;
  min?: number;
  max?: number;
  tip?: string;
}>();
const emit = defineEmits<{ "update:modelValue": [value: number] }>();
const id = useId();

function onInput(v: string | number) {
  const n = Number(v);
  if (v === "" || !Number.isFinite(n)) return;
  if ((props.min !== undefined && n < props.min) || (props.max !== undefined && n > props.max)) return;
  emit("update:modelValue", n);
}

/** En sortie, le champ remontre la valeur réellement utilisée. */
function onBlur(e: Event) {
  (e.target as HTMLInputElement).value = String(props.modelValue ?? "");
}
</script>

<template>
  <div class="flex min-w-0 flex-col justify-end gap-1">
    <Label :for="id" class="text-xs text-muted-foreground" :class="tip ? 'flex items-center gap-0' : ''">
      {{ label }}<template v-if="unit"> ({{ unit }})</template>
      <InfoTip v-if="tip" :text="tip" />
    </Label>
    <Input
      :id="id"
      type="number"
      :model-value="modelValue"
      :step="step ?? 0.5"
      :min="min"
      :max="max"
      @update:model-value="onInput"
      @blur="onBlur"
    />
  </div>
</template>
