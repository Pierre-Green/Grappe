<script setup lang="ts">
// Les paliers de couleur du ballon dessiné.
import { balloonColors, BALLOON_STEP_DB } from "../viewer/SpeakerViewer";
import { useSpeakerEditor } from "../context";
import { computed } from "vue";

const { loaded } = useSpeakerEditor().acoustics;
// Relues à chaque ballon : le thème a pu changer.
const colors = computed(() => (loaded.value ? balloonColors().map((c) => c.getStyle()) : []));
</script>

<template>
  <div class="text-xs text-muted-foreground">
    Sous le plus fort niveau, en dB
    <div class="mt-1 flex">
      <div v-for="(c, i) in colors" :key="i" class="flex-1">
        <div class="h-2.5" :style="{ background: c }" />
        <span class="tabular-nums">{{ i === 0 ? "0" : `−${i * BALLOON_STEP_DB}` }}</span>
      </div>
    </div>
  </div>
</template>
