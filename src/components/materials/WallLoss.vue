<script setup lang="ts">
// Ce que le son perd en traversant une paroi, par octave. Le calcul est dans Rust.
import { ref, watch } from "vue";
import { api } from "@/lib/api";
import { decimal, shortHz } from "@/lib/format";
import { coalesced } from "@/lib/objects";
import type { Matter, Wall } from "@/lib/types";

const props = defineProps<{ matter: Matter; thicknessMm: number }>();
/** Au-delà, une barre pleine : c'est déjà le silence derrière. */
const FULL_DB = 60;
const wall = ref<Wall | null>(null);
const error = ref<string | null>(null);
const read = coalesced(async () => {
  try {
    wall.value = await api.materialWall(props.matter, props.thicknessMm);
    error.value = null;
  } catch (e) {
    wall.value = null;
    error.value = String(e);
  }
});
watch(() => JSON.stringify([props.matter, props.thicknessMm]), () => void read(), { immediate: true });
</script>

<template>
  <p v-if="error" role="alert" class="text-xs text-destructive">{{ error }}</p>
  <div v-else-if="wall" class="flex flex-col gap-1.5">
    <p class="text-xs text-muted-foreground tabular-nums">{{ decimal(wall.massKgM2, wall.massKgM2 < 10 ? 1 : 0) }} kg/m². Perte à la traversée, en dB :</p>
    <ul class="grid grid-cols-9 gap-1 text-center text-[11px] tabular-nums">
      <li v-for="(hz, i) in wall.bandsHz" :key="hz" class="flex flex-col gap-0.5">
        <span class="font-medium">{{ Math.round(wall.throughDb[i]) }}</span>
        <span class="flex h-10 items-end rounded-sm bg-muted" aria-hidden="true">
          <span class="w-full rounded-sm bg-primary" :style="{ height: `${Math.min(100, (100 * wall.throughDb[i]) / FULL_DB)}%` }" />
        </span>
        <span class="text-muted-foreground">{{ shortHz(hz).replace(".", ",") }}</span>
      </li>
    </ul>
  </div>
</template>
