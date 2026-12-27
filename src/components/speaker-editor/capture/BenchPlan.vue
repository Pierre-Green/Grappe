<script setup lang="ts">
// Ce que le banc doit parcourir.
import NumField from "@/components/common/NumField.vue";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { Coverage } from "@/lib/types";
import { useSpeakerEditor } from "../context";
import { deg, SYMMETRIES } from "../labels";

const { plan, started, running } = useSpeakerEditor().capture;
const COVERAGES: { value: Coverage; label: string }[] = [
  { value: "axis", label: "Dans l'axe seulement" },
  { value: "horizontal", label: "Coupe horizontale" },
  { value: "vertical", label: "Coupe verticale" },
  { value: "cuts", label: "Les deux coupes" },
  { value: "balloon", label: "Ballon complet" },
];
/** Diviseurs de 90° : la grille retombe sur les deux coupes. */
const STEPS = [1, 2, 2.5, 5, 10, 15, 30];
</script>

<template>
  <fieldset class="grid grid-cols-2 gap-2" :disabled="started || running">
    <div class="flex min-w-0 flex-col gap-1">
      <Label class="text-xs text-muted-foreground">À mesurer</Label>
      <Select v-model="plan.coverage">
        <SelectTrigger class="w-full" aria-label="À mesurer"><SelectValue /></SelectTrigger>
        <SelectContent><SelectItem v-for="c in COVERAGES" :key="c.value" :value="c.value">{{ c.label }}</SelectItem></SelectContent>
      </Select>
    </div>
    <div class="flex min-w-0 flex-col gap-1">
      <Label class="text-xs text-muted-foreground">Symétrie de l'enceinte</Label>
      <Select v-model="plan.symmetry">
        <SelectTrigger class="w-full" aria-label="Symétrie"><SelectValue /></SelectTrigger>
        <SelectContent><SelectItem v-for="s in SYMMETRIES" :key="s.value" :value="s.value">{{ s.label }}</SelectItem></SelectContent>
      </Select>
    </div>
    <div class="flex min-w-0 flex-col gap-1">
      <Label class="text-xs text-muted-foreground">Pas</Label>
      <Select :model-value="String(plan.stepDeg)" @update:model-value="plan.stepDeg = Number($event)">
        <SelectTrigger class="w-full" aria-label="Pas"><SelectValue /></SelectTrigger>
        <SelectContent><SelectItem v-for="s in STEPS" :key="s" :value="String(s)">{{ deg(s) }}</SelectItem></SelectContent>
      </Select>
    </div>
    <div class="flex min-w-0 flex-col gap-1">
      <Label class="text-xs text-muted-foreground">Jusqu'à</Label>
      <Select :model-value="String(plan.widestDeg)" @update:model-value="plan.widestDeg = Number($event)">
        <SelectTrigger class="w-full" aria-label="Écart maximal à l'axe"><SelectValue /></SelectTrigger>
        <SelectContent>
          <SelectItem value="60">60° de l'axe</SelectItem>
          <SelectItem value="90">90°, l'avant</SelectItem>
          <SelectItem value="180">180°, l'arrière compris</SelectItem>
        </SelectContent>
      </Select>
    </div>
    <NumField v-model="plan.distanceM" label="Distance du micro" unit="m" :step="0.1" :min="0.1" :max="100" />
  </fieldset>
</template>
