<script setup lang="ts">
// Ce que montre le centre, puis ce qui s'affiche dans la salle.
// Bande, référence, paliers et grille se règlent dans la légende (`LevelLegend`).
import { Headphones } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import { usePanels } from "@/composables/usePanels";
import { useProjectContext } from "../context";

const { prediction, listening, layout } = useProjectContext();
const { active: listens } = listening;
const { display } = prediction;
const panels = usePanels();
</script>

<template>
  <div class="flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-border bg-card px-3 py-2">
    <SegmentedControl
      v-model="layout.center"
      label="Vue centrale"
      :options="[{ value: 'room', label: 'Salle' }, { value: 'both', label: 'Salle et charges' }, { value: 'loads', label: 'Charges' }]"
    />
    <template v-if="layout.center !== 'loads'">
      <div class="flex items-center gap-4">
        <span class="flex items-center gap-1.5">
          <Checkbox id="show-axes" v-model="display.axes" /><Label for="show-axes" class="text-xs">Axes</Label>
        </span>
        <span class="flex items-center gap-1.5">
          <Checkbox id="show-hoists" v-model="display.hoists" /><Label for="show-hoists" class="text-xs">Levage</Label>
        </span>
        <span class="flex items-center gap-1.5">
          <Checkbox id="show-slice" v-model="display.slice" /><Label for="show-slice" class="text-xs">Coupe</Label>
        </span>
      </div>
      <div class="ml-auto flex gap-1">
        <!-- La liste, qui a le sien, est masquée. -->
        <Button v-if="!panels.room.left" size="sm" variant="outline" @click="layout.adding = { at: null }">+ Source</Button>
        <Button size="sm" :variant="listens ? 'default' : 'outline'" :aria-pressed="listens" @click="listens ? listening.stop() : listening.start()">
          <Headphones />Écouter
        </Button>
      </div>
    </template>
  </div>
</template>
