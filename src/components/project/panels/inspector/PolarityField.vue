<script setup lang="ts">
// Polarité d'une grappe ou d'une enceinte posée.
import { Checkbox } from "@/components/ui/checkbox";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { useProjectContext } from "../../context";

const inverted = defineModel<boolean>({ required: true });
const { scene } = useProjectContext().project;
</script>

<template>
  <label class="flex items-center gap-2 text-xs">
    <Checkbox v-model="inverted" />
    Polarité inversée
    <InfoTip text="Retard et polarité comptent dans le grave : sous 160 Hz, grappes, subs et enceintes s'ajoutent avec leur phase. Au-dessus de 320 Hz ils s'ajoutent en énergie, sauf les subs entre eux : la carte ne bouge plus, mais l'écoute garde les retards." />
  </label>
  <p v-if="scene && scene.phase !== 'real'" class="text-xs text-status-warn">Phase idéale : le retard et la polarité sont ignorés. Repasse sur « réelle » dans la légende de la carte pour les régler.</p>
</template>
