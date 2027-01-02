<script setup lang="ts">
// Le grave calculé comme une onde, et où en est ce calcul.
import { computed } from "vue";
import { Checkbox } from "@/components/ui/checkbox";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { decimal, formatHz } from "@/lib/format";
import { useProjectContext } from "../../context";

const { project, prediction } = useProjectContext();
const { scene } = project;
const { waves, wavesWanted } = prediction;

/** Ce qui manque pour que ce calcul change quelque chose. */
const missing = computed(() => {
  const s = scene.value;
  if (!s) return null;
  if (s.phase !== "real") return "Il demande la phase réelle : les cartes utilisent le calcul rapide.";
  if (!wavesWanted.value) return "Choisis un sol, ou donne un matériau à un objet 3D : sans eux, rien ne change le son direct.";
  return null;
});
</script>

<template>
  <section v-if="scene" class="flex flex-col gap-2">
    <label class="flex items-center gap-2 text-sm font-semibold">
      <Checkbox v-model="scene.waves" />
      Calcul d'ondes dans le grave
      <InfoTip text="Jusqu'à 175 Hz, le son contourne les objets, résonne dans la salle et traverse les parois légères. Il faut quelques secondes après chaque changement, davantage sans bonne carte graphique ; en attendant, la carte montre le calcul rapide. L'écoute, l'autofilter et les gains proposés ne s'en servent pas." />
    </label>
    <template v-if="scene.waves">
      <p v-if="missing" class="text-xs text-muted-foreground">{{ missing }}</p>
      <p v-else-if="waves.error" role="alert" class="text-xs wrap-anywhere text-destructive">Calcul d'ondes impossible : {{ waves.error }}. Les cartes utilisent le calcul rapide.</p>
      <p v-else-if="waves.done" role="status" class="text-xs text-muted-foreground tabular-nums">
        À jour jusqu'à {{ formatHz(Math.round(waves.done.topHz)) }}, en {{ decimal(waves.done.tookS) }} s ({{ waves.done.engine }}).
        <template v-if="waves.done.topHz < 150">La scène est trop étendue pour aller plus haut.</template>
      </p>
      <p v-else role="status" class="text-xs text-muted-foreground">Calcul en cours… Les cartes montrent le calcul rapide.</p>
    </template>
  </section>
</template>
