<script setup lang="ts">
import NumField from "@/components/common/NumField.vue";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { useProjectContext } from "../../context";

const { scene } = useProjectContext().project;
</script>

<template>
  <section v-if="scene" class="flex flex-col gap-2">
    <h2 class="flex items-center text-sm font-semibold">
      Air
      <InfoTip text="Absorption atmosphérique selon ISO 9613-1. Elle compte surtout au-dessus de 4 kHz, et un air sec absorbe beaucoup plus." />
    </h2>
    <div class="grid grid-cols-2 gap-2">
      <NumField v-model="scene.atmosphere.temperatureC" label="Température" unit="°C" :step="1" :min="-20" :max="50" />
      <NumField v-model="scene.atmosphere.humidityPct" label="Humidité" unit="%" :step="5" :min="5" :max="100" />
    </div>
  </section>
</template>
