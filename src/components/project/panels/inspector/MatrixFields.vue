<script setup lang="ts">
// Ce que la source reçoit du morceau écouté : un gain par canal, vide pour −∞.
import { computed, useId } from "vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { CHANNELS, mono, only, sameMatrix, setFeed } from "@/lib/matrix";
import type { Channel, Matrix } from "@/lib/types";

const MIN_DB = -60;
const MAX_DB = 6;

const matrix = defineModel<Matrix>({ required: true });
const id = useId();

const presets = [...CHANNELS.map((c) => ({ value: c as string, label: c as string, matrix: () => only(c) })), { value: "mono", label: "Mono", matrix: mono }];
/** Vide quand le mélange est réglé à la main. */
const preset = computed({
  get: () => presets.find((p) => sameMatrix(p.matrix(), matrix.value))?.value ?? "",
  set: (v) => (matrix.value = presets.find((p) => p.value === v)!.matrix()),
});

const gain = (c: Channel) => matrix.value.find((f) => f.channel === c)?.gainDb;
/** À la validation seulement : un champ qu'on vide pour retaper ne coupe rien. */
function commit(channel: Channel, e: Event) {
  const input = e.target as HTMLInputElement;
  const typed = input.value.trim() === "" ? null : Math.min(MAX_DB, Math.max(MIN_DB, Number(input.value)));
  // Une saisie illisible arrive vide : elle ne vaut pas −∞.
  if (!input.validity.badInput) matrix.value = setFeed(matrix.value, channel, typed);
  input.value = String(gain(channel) ?? "");
}
</script>

<template>
  <div role="group" aria-label="Matriçage" class="flex flex-col gap-2">
    <div class="flex items-center justify-between gap-2">
      <span class="flex items-center text-xs text-muted-foreground">
        Matriçage
        <InfoTip text="Ce que cette source reçoit du morceau, en mode écoute. L ou R : ce canal seul, à 0 dB. Mono : les deux à −6 dB. Un champ vide vaut −∞ : le canal n'arrive pas. Les cartes de niveau n'en tiennent pas compte." />
      </span>
      <SegmentedControl v-model="preset" label="Matriçage courant" :options="presets" />
    </div>
    <div class="grid grid-cols-2 gap-2">
      <div v-for="c in CHANNELS" :key="c" class="flex min-w-0 flex-col gap-1">
        <Label :for="`${id}-${c}`" class="text-xs text-muted-foreground">Canal {{ c }} (dB)</Label>
        <Input :id="`${id}-${c}`" type="number" placeholder="−∞" step="0.5" :min="MIN_DB" :max="MAX_DB" :model-value="gain(c) ?? ''" @change="commit(c, $event)" />
      </div>
    </div>
  </div>
</template>
