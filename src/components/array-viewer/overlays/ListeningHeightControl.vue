<script setup lang="ts">
// Le réglage de la ligne d'écoute. Hauteur d'oreille d'un public debout par
// défaut (1700 mm) : gradins, assis ou balcon se règlent ici.

const model = defineModel<number>({ required: true });

const MIN_MM = 0;
const MAX_MM = 20000;

function onInput(e: Event) {
  // Vide ou en cours de frappe (« - ») : la hauteur d'avant reste.
  const value = (e.target as HTMLInputElement).valueAsNumber;
  if (!Number.isFinite(value)) return;
  model.value = Math.min(Math.max(value, MIN_MM), MAX_MM);
}
/** Le champ quitté montre la hauteur qui sert, même laissé vide ou hors bornes. */
const settle = (e: Event) => ((e.target as HTMLInputElement).value = String(model.value));
</script>

<template>
  <label
    class="flex items-center gap-1.5 rounded-md border border-border bg-card/90 px-2 py-1 font-mono text-[11px] text-muted-foreground"
  >
    <span>écoute</span>
    <input
      :value="model"
      type="number"
      :min="MIN_MM"
      :max="MAX_MM"
      step="50"
      class="w-16 rounded-sm border border-border bg-background px-1 py-0.5 text-right font-mono text-[11px] text-foreground"
      @input="onInput"
      @change="settle"
    />
    <span>mm</span>
  </label>
</template>
