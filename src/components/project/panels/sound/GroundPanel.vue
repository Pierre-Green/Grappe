<script setup lang="ts">
// Le sol de la salle : ce qu'il renvoie.
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { api } from "@/lib/api";
import { useProjectContext } from "../../context";
import MaterialSelect from "../MaterialSelect.vue";

const { scene } = useProjectContext().project;
</script>

<template>
  <section v-if="scene" class="flex flex-col gap-2">
    <div class="flex items-center justify-between">
      <h2 class="flex items-center text-sm font-semibold">
        Sol
        <InfoTip text="Plat, sans fin, à l'altitude 0. Il renvoie le son une fois vers chaque point. Là où le public est debout et serré, choisis un matériau de la famille Public : il en renvoie beaucoup moins." />
      </h2>
      <button class="text-xs text-primary hover:underline" @click="api.openLibrary('materials')">Modifier les matériaux</button>
    </div>
    <MaterialSelect v-model="scene.groundMaterialId" label="Matériau du sol" none="Aucun (champ libre)" />
  </section>
</template>
