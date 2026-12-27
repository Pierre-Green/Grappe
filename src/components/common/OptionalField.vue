<script setup lang="ts">
// Nombre facultatif : le champ vide veut dire « non renseigné ».
import { useId } from "vue";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

const props = defineProps<{ label: string; unit?: string; empty?: string; step?: number; min?: number; max?: number; tip?: string }>();
const model = defineModel<number | null | undefined>({ required: true });
const id = useId();

function onChange(e: Event) {
  const field = e.target as HTMLInputElement;
  const n = field.valueAsNumber;
  if (field.value === "") model.value = null;
  else if (n >= (props.min ?? -Infinity) && n <= (props.max ?? Infinity)) model.value = n;
  else field.value = String(model.value ?? "");
}
</script>

<template>
  <div class="flex min-w-0 flex-col justify-end gap-1">
    <Label :for="id" class="flex items-center gap-0 text-xs text-muted-foreground">
      {{ label }}<template v-if="unit">&nbsp;({{ unit }})</template>
      <InfoTip v-if="tip" :text="tip" />
    </Label>
    <Input
      :id="id" type="number" :model-value="model ?? ''" :placeholder="empty" :step="step ?? 1" :min="min" :max="max"
      @change="onChange"
    />
  </div>
</template>
