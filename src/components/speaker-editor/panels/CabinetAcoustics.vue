<script setup lang="ts">
// Ce que rayonne un sub ou une point source sans accastillage, d'après sa fiche.
import NumField from "@/components/common/NumField.vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import type { CabinetModel } from "@/lib/types";

defineProps<{ cabinet: CabinetModel; readonly?: boolean }>();
</script>

<template>
  <div class="flex flex-col gap-5 text-sm">
    <fieldset :disabled="readonly" class="flex flex-col gap-5">
      <SegmentedControl
        v-model="cabinet.kind" label="Type d'enceinte" class="self-start"
        :options="[{ value: 'subwoofer', label: 'Sub' }, { value: 'pointSource', label: 'Point source' }]"
      />
      <section class="flex flex-col gap-2">
        <h3 class="text-sm font-semibold">Rayonnement</h3>
        <div class="grid grid-cols-2 gap-2">
          <NumField v-model="cabinet.bandHz[0]" label="De" unit="Hz" :step="5" :min="10" :max="cabinet.bandHz[1] - 1" />
          <NumField v-model="cabinet.bandHz[1]" label="À" unit="Hz" :step="5" :min="cabinet.bandHz[0] + 1" :max="24000" />
          <template v-if="cabinet.kind === 'pointSource'">
            <NumField v-model="cabinet.coverageHorizontalDeg" label="Horizontal" unit="°" :step="5" :min="5" :max="360" />
            <NumField v-model="cabinet.coverageVerticalDeg" label="Vertical" unit="°" :step="5" :min="5" :max="360" />
          </template>
        </div>
      </section>
    </fieldset>
    <p class="text-xs text-muted-foreground">
      Bande utile à −6 dB, filtre compris{{ cabinet.kind === "pointSource" ? ", ouvertures nominales à −6 dB" : "" }}.
      {{ cabinet.kind === "subwoofer" ? "Un sub est supposé omnidirectionnel : un montage cardioïde se fait avec plusieurs subs, retard et polarité." : "" }}
      Le niveau est relatif : règle le gain de chaque enceinte dans le projet.
    </p>
  </div>
</template>
