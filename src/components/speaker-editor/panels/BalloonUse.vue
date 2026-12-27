<script setup lang="ts">
// Enregistrer un relevé, est-ce aussi refaire le ballon ?
import { computed } from "vue";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { useSpeakerEditor } from "../context";
import { plural } from "../labels";
import type { BalloonUse } from "../useSpeakerDocument";

const { way } = defineProps<{ /** Voie du relevé qu'on enregistre. */ way: string }>();
const use = defineModel<BalloonUse>({ required: true });
const { data, replaced } = useSpeakerEditor().document;
const used = computed(() => data.value?.measurements.filter((m) => m.predictionHz && replaced(way, m)).length ?? 0);
const imported = computed(() => (data.value?.balloons && !data.value.balloons.madeFrom ? data.value.balloons.source : null));
</script>

<template>
  <div class="flex flex-col gap-2 rounded-lg bg-muted p-3">
    <Label class="flex items-center gap-2 text-xs">
      <Checkbox :model-value="use.make" @update:model-value="use = { ...use, make: $event === true }" />
      Fabriquer le ballon avec ce relevé
    </Label>
    <Label v-if="use.make && used > 0" class="flex items-center gap-2 text-xs">
      <Checkbox :model-value="use.alone" @update:model-value="use = { ...use, alone: $event === true }" />
      Mettre de côté {{ used > 1 ? `les ${plural(used, "relevé")} déjà utilisés` : "le relevé déjà utilisé" }}
    </Label>
    <p v-if="use.make && imported" class="text-xs text-status-warn">Il prendra la place du ballon importé « {{ imported }} ».</p>
  </div>
</template>
