<script setup lang="ts">
// Les positions du micro : en choisir une, la régler, l'enlever.
import { computed, ref } from "vue";
import { CheckIcon, XIcon } from "@lucide/vue";
import NumField from "@/components/common/NumField.vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import { decimal } from "@/lib/format";
import type { Point3 } from "@/lib/types";
import { useSpeakerEditor } from "../context";
import { micAngles, micDirection, placeText } from "../labels";

const { capture } = useSpeakerEditor();
const { points, point, selected, mode, running } = capture;
type System = "angles" | "distances";
const system = ref<System>("angles");
const SYSTEMS: { value: System; label: string }[] = [
  { value: "angles", label: "Angles" },
  { value: "distances", label: "Mètres" },
];
const AXES = ["Devant", "À gauche", "En haut"];
const round = (v: number) => Math.round(v * 1000) / 1000 + 0;
const metres = computed(() => (point.value ? micDirection(point.value.mic).map((v) => round(v * point.value!.mic.distanceM)) : []));
function move(axis: number, value: number) {
  const next = [...metres.value] as Point3;
  next[axis] = value;
  const mic = micAngles(next);
  // Au point d'origine, il n'y a plus de direction.
  if (mic.distanceM >= 0.01) capture.place(selected.value, mic);
}
</script>

<template>
  <div class="flex flex-col gap-3">
    <ol class="flex max-h-56 flex-col gap-0.5 overflow-y-auto" aria-label="Positions du micro">
      <li
        v-for="(p, i) in points" :key="i" class="flex items-center gap-1 rounded-md pr-1 hover:bg-accent"
        :class="i === selected ? 'bg-accent text-accent-foreground' : ''"
      >
        <button class="flex min-w-0 flex-1 items-baseline gap-2 px-2 py-1 text-left" :aria-current="i === selected" @click="selected = i">
          <span class="w-5 shrink-0 text-xs text-muted-foreground tabular-nums">{{ i + 1 }}</span>
          <span class="flex min-w-0 flex-1 flex-col">
            <span v-if="p.name" class="truncate text-xs text-muted-foreground" :title="p.name">{{ p.name }}</span>
            <span class="truncate">{{ placeText(p.mic) }}</span>
          </span>
          <span class="shrink-0 text-xs text-muted-foreground tabular-nums">{{ decimal(p.mic.distanceM, 2) }} m</span>
        </button>
        <CheckIcon v-if="mode === 'points' && p.done" class="size-3.5 shrink-0 text-status-ok" aria-label="Mesurée" />
        <button
          v-if="mode === 'points' && points.length > 1" class="rounded p-1 text-muted-foreground hover:text-foreground disabled:opacity-40"
          :aria-label="`Enlever la position ${i + 1}`" :disabled="running" @click="capture.remove(i)"
        >
          <XIcon class="size-3.5" />
        </button>
      </li>
    </ol>
    <fieldset v-if="point" class="flex flex-col gap-2" :disabled="running">
      <div class="flex items-center justify-between">
        <legend class="text-xs font-medium">Position {{ selected + 1 }}</legend>
        <SegmentedControl v-model="system" label="Placer le micro par" :options="SYSTEMS" />
      </div>
      <div v-if="system === 'angles'" class="grid grid-cols-3 gap-2">
        <NumField v-model="point.mic.horizontalDeg" label="Horizontal" unit="°" :step="5" :min="-180" :max="180" />
        <NumField v-model="point.mic.verticalDeg" label="Vertical" unit="°" :step="5" :min="-90" :max="90" />
        <NumField v-model="point.mic.distanceM" label="Distance" unit="m" :step="0.1" :min="0.01" :max="1000" />
      </div>
      <div v-else class="grid grid-cols-3 gap-2">
        <NumField
          v-for="(a, i) in AXES" :key="a" :model-value="metres[i]" :label="a" unit="m" :step="0.1" :min="-1000" :max="1000"
          @update:model-value="move(i, $event)"
        />
      </div>
      <p class="text-xs text-muted-foreground">Vu de l'enceinte, positif à gauche et en haut. Tu peux aussi faire glisser le micro dans la vue 3D.</p>
    </fieldset>
  </div>
</template>
