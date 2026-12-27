<script setup lang="ts">
// Ce qui manque pour se fier aux charges : des cotes jamais relues, ou des goupilles et des
// tôles que personne n'a données.
defineProps<{ names?: string[]; withoutHardware?: string[] }>();
</script>

<template>
  <div v-if="names?.length || withoutHardware?.length" role="status" class="flex flex-col gap-1 rounded-md border border-status-warn/50 bg-status-warn/10 p-2 text-xs">
    <p v-if="names?.length">
      Charges provisoires : personne n'a confirmé les cotes de {{ names.join(", ") }}. Relis-les dans leur éditeur, depuis la
      bibliothèque, puis mets le projet à jour.
    </p>
    <p v-if="withoutHardware?.length">
      Charges non vérifiées : les goupilles et les tôles de {{ withoutHardware.join(", ") }} ne sont pas renseignées. Donne-les
      dans l'éditeur d'enceinte, depuis la bibliothèque, puis mets le projet à jour.
    </p>
  </div>
</template>
