<script setup lang="ts">
// Aperçu et fiche courte de la source choisie.
import { defineAsyncComponent } from "vue";
import SideDrawing from "./SideDrawing.vue";
import { useSourcePreview, type Previewed } from "./useSourcePreview";

const SourceCanvas = defineAsyncComponent(() => import("./SourceCanvas.vue"));
const props = defineProps<{ target: Previewed }>();
const sheet = useSourcePreview(() => props.target);
</script>

<template>
  <div class="flex min-h-0 flex-col gap-3">
    <template v-if="sheet">
      <div class="h-52 shrink-0 rounded-lg border border-border overflow-hidden bg-background">
        <SourceCanvas v-if="sheet.boxes.length > 0" :id="sheet.id" :boxes="sheet.boxes" :label="`Aperçu 3D de ${sheet.name}`" />
        <SideDrawing v-else-if="sheet.shapes?.length" class="p-2" :shapes="sheet.shapes" :label="`Silhouette de ${sheet.name}`" />
        <p v-else class="flex h-full items-center justify-center text-center text-xs text-muted-foreground">Pas d'aperçu.</p>
      </div>
      <h3 class="font-semibold">{{ sheet.name }}</h3>
      <dl class="flex flex-col gap-1.5 text-xs tabular-nums">
        <div v-for="[label, value, alarm] in sheet.rows" :key="label" class="flex justify-between gap-3">
          <dt class="text-muted-foreground">{{ label }}</dt>
          <dd class="text-right" :class="alarm ? 'font-medium text-status-alarm' : ''">{{ value }}</dd>
        </div>
      </dl>
      <p v-if="sheet.error" class="text-xs text-destructive">{{ sheet.error }}</p>
    </template>
    <p v-else class="m-auto text-center text-xs text-muted-foreground">Choisis une source pour voir son aperçu.</p>
  </div>
</template>
