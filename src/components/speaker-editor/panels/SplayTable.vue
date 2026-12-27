<script setup lang="ts">
// Les angles percés : les seuls possibles. Chaque trou est sur l'une des deux rangées.
import { XIcon } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { decimal } from "@/lib/format";
import type { CrownHoleReport, SpeakerModel } from "@/lib/types";

const { speaker, holes } = defineProps<{ speaker: SpeakerModel; holes: CrownHoleReport[]; readonly: boolean }>();

const inner = (s: number) => speaker.crown.innerSplays.includes(s);
const hole = (s: number) => holes.find((h) => h.splayDeg === s);
const up = (a: number, b: number) => a - b;
function setInner(s: number, on: boolean) {
  const rest = speaker.crown.innerSplays.filter((x) => x !== s);
  speaker.crown.innerSplays = on ? [...rest, s].sort(up) : rest;
}
/** Le trou garde sa rangée quand son angle change. */
function change(from: number, e: Event) {
  const field = e.target as HTMLInputElement;
  const to = field.valueAsNumber;
  if (!(to >= 0 && to <= 90) || speaker.splayGrid.includes(to)) return void (field.value = String(from));
  const replace = (list: number[]) => list.map((s) => (s === from ? to : s)).sort(up);
  speaker.splayGrid = replace(speaker.splayGrid);
  speaker.crown.innerSplays = replace(speaker.crown.innerSplays);
  if (speaker.frameHoleSplay === from) speaker.frameHoleSplay = to;
}
function remove(s: number) {
  speaker.splayGrid = speaker.splayGrid.filter((x) => x !== s);
  setInner(s, false);
  if (speaker.frameHoleSplay === s) speaker.frameHoleSplay = speaker.splayGrid[0];
}
const add = () => (speaker.splayGrid = [...speaker.splayGrid, Math.min(90, Math.max(...speaker.splayGrid) + 1)]);
</script>

<template>
  <div class="flex flex-col gap-1.5">
    <table class="w-full text-xs tabular-nums">
      <thead>
        <tr class="text-left text-muted-foreground">
          <th class="pb-1 pl-1.5 font-normal">Angle (°)</th>
          <th class="pb-1 font-normal">Rangée</th>
          <th class="pb-1 text-right font-normal">
            <span class="inline-flex items-center">Jour (mm)<InfoTip text="Écartement vertical des coins avant à ce cran : l'espace entre les deux caissons." /></span>
          </th>
          <th class="w-6"><span class="sr-only">Retirer</span></th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="s in speaker.splayGrid" :key="s">
          <td class="w-20 p-0.5">
            <input
              type="number" step="0.5" :value="s" :aria-label="`Angle ${s}°`"
              class="h-7 w-full rounded-md border border-transparent bg-transparent px-1.5 hover:border-input focus:border-ring focus:outline-none"
              @change="change(s, $event)"
            />
          </td>
          <td>
            <button type="button" class="rounded-md px-1.5 py-1 enabled:hover:bg-accent" :title="readonly ? undefined : 'Changer de rangée'" @click="setInner(s, !inner(s))">
              {{ inner(s) ? "intérieure" : "extérieure" }}
            </button>
          </td>
          <td class="text-right">{{ hole(s) ? decimal(-hole(s)!.offset.verticalMm, 2).replace("-", "−") : "" }}</td>
          <td>
            <button
              v-if="!readonly && speaker.splayGrid.length > 1" type="button" class="rounded p-1 text-muted-foreground hover:text-destructive"
              :aria-label="`Retirer l'angle ${s}°`" @click="remove(s)"
            >
              <XIcon class="size-3.5" />
            </button>
          </td>
        </tr>
      </tbody>
    </table>
    <Button v-if="!readonly && Math.max(...speaker.splayGrid) < 90" size="xs" variant="outline" class="self-start" @click="add">+ Angle</Button>
  </div>
</template>
