<script setup lang="ts">
// Où en est le morceau. On glisse ou on clique pour aller ailleurs ; les flèches
// avancent et reculent de 5 s.
import { computed, ref } from "vue";
import { formatDuration } from "@/lib/format";

const props = defineProps<{ positionS: number; durationS: number; disabled: boolean }>();
const emit = defineEmits<{ seek: [seconds: number] }>();

/** Là où on glisse : le morceau, lui, continue jusqu'au relâchement. */
const aimed = ref<number | null>(null);
const shown = computed(() => Math.min(aimed.value ?? props.positionS, props.durationS));

const value = (e: Event) => Number((e.target as HTMLInputElement).value);
function release(e: Event) {
  emit("seek", value(e));
  aimed.value = null;
}
/** Relâché là où on l'avait pris, le curseur ne dit rien : il faut quand même le rendre. */
const grab = () => window.addEventListener("pointerup", () => setTimeout(() => (aimed.value = null)), { once: true });

const STEPS_S: Record<string, number> = { ArrowLeft: -5, ArrowDown: -5, ArrowRight: 5, ArrowUp: 5 };
function step(e: KeyboardEvent) {
  const by = STEPS_S[e.key];
  if (!by) return;
  e.preventDefault();
  emit("seek", Math.min(Math.max(props.positionS + by, 0), props.durationS));
}
</script>

<template>
  <div class="flex w-full items-center gap-2 tabular-nums text-muted-foreground">
    <span class="w-10 text-right">{{ formatDuration(shown) }}</span>
    <input
      type="range" min="0" :max="durationS" step="0.1" :value="shown" :disabled="disabled"
      aria-label="Position dans le morceau" :aria-valuetext="`${formatDuration(shown)} sur ${formatDuration(durationS)}`"
      class="min-w-0 flex-1 accent-primary disabled:opacity-50"
      @input="aimed = value($event)" @change="release" @pointerdown="grab" @keydown="step"
    />
    <span class="w-10">{{ formatDuration(durationS) }}</span>
  </div>
</template>
