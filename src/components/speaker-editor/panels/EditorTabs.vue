<script setup lang="ts">
// Physique ou acoustique. Un onglet signale ce qui demande attention quand on est dans l'autre.
import { nextTick } from "vue";
import { BoxIcon, MicIcon, TriangleAlertIcon, Volume2Icon } from "@lucide/vue";
import { useSpeakerEditor } from "../context";
import type { EditorTab } from "../useSpeakerDocument";

const { document: doc, capture } = useSpeakerEditor();
const { tab, report } = doc;
const { running } = capture;
const TABS = [
  { value: "physical", label: "Physique", icon: BoxIcon },
  { value: "acoustic", label: "Acoustique", icon: Volume2Icon },
] satisfies { value: EditorTab; label: string; icon: unknown }[];

async function step() {
  tab.value = tab.value === "physical" ? "acoustic" : "physical";
  await nextTick();
  document.getElementById(`speaker-editor-${tab.value}`)?.focus();
}
</script>

<template>
  <div role="tablist" aria-label="Enceinte" class="flex shrink-0 gap-1 text-sm" @keydown.left.prevent="step" @keydown.right.prevent="step">
    <button
      v-for="t in TABS" :id="`speaker-editor-${t.value}`" :key="t.value" type="button" role="tab"
      class="flex items-center gap-1.5 rounded-md px-3 py-1 hover:bg-accent hover:text-accent-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
      :class="tab === t.value ? 'bg-accent font-medium text-accent-foreground' : 'text-muted-foreground'"
      :aria-selected="tab === t.value" :tabindex="tab === t.value ? 0 : -1" aria-controls="speaker-editor-panel" @click="tab = t.value"
    >
      <component :is="t.icon" class="size-3.5" />{{ t.label }}
      <TriangleAlertIcon v-if="t.value === 'physical' && report?.problem" class="size-3.5 text-status-alarm" role="img" aria-label="À corriger" />
      <MicIcon v-if="t.value === 'acoustic' && running" class="size-3.5 animate-pulse text-primary" role="img" aria-label="Mesure en cours" />
    </button>
  </div>
</template>
