<script setup lang="ts">
// Résumé des charges, toujours visible ; le détail est dans la vue « Charges ».
import { computed } from "vue";
import { Button } from "@/components/ui/button";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import ProvisionalLoads from "@/components/part-editor/ProvisionalLoads.vue";
import { formatKg, formatPercent } from "@/lib/format";
import type { PlacedArray } from "@/lib/types";
import { useProjectContext } from "../../context";

const props = defineProps<{ array: PlacedArray }>();
const { prediction, layout } = useProjectContext();
const view = computed(() => prediction.result.value?.arrays.find((a) => a.id === props.array.id));
const loads = computed(() => view.value?.loads);
/** Un dépassement déjà trouvé s'affiche, même si tout n'est pas vérifié. */
const unverified = computed(() => !!loads.value?.withoutHardware?.length && loads.value.utilizationWorst <= 1);
</script>

<template>
  <p v-if="view?.error" role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 p-2 text-xs text-destructive">
    {{ view.error }}
  </p>
  <div v-else-if="loads" class="rounded-lg border border-border p-3 text-xs">
    <ProvisionalLoads :names="loads.toConfirm" :without-hardware="loads.withoutHardware" class="mb-2" />
    <dl class="grid grid-cols-[1fr_auto] gap-x-3 gap-y-1 tabular-nums">
      <dt class="text-muted-foreground">Masse, bumper compris</dt>
      <dd>{{ formatKg(loads.massKg) }}</dd>
      <template v-for="(h, i) in loads.hoists" :key="i">
        <dt class="truncate text-muted-foreground">{{ h.label }}</dt>
        <dd :class="h.overloaded ? 'font-medium text-status-alarm' : ''">
          {{ formatKg(h.loadKg) }}<template v-if="h.wllKg !== null"> / {{ formatKg(h.wllKg) }}</template>
        </dd>
      </template>
      <dt class="flex items-center text-muted-foreground">
        Pièce la plus chargée
        <InfoTip text="Part de l'admissible, coefficient de sécurité compris : 100 % est la limite. Jonctions et accrochage du bumper confondus. Les charges aux points de levage comprennent le facteur dynamique des réglages." />
      </dt>
      <dd :class="loads.utilizationWorst > 1 ? 'font-medium text-status-alarm' : ''">
        {{ unverified ? "Non vérifié" : formatPercent(loads.utilizationWorst) }}
      </dd>
    </dl>
    <p v-if="!unverified" :class="loads.utilizationWorst > 1 ? 'text-status-alarm' : 'text-muted-foreground'">
      {{ loads.governing }}<template v-if="loads.utilizationWorst > 1"> : l'admissible est dépassé</template>
    </p>
    <Button v-if="layout.center === 'room'" size="xs" variant="outline" class="mt-2 w-full" @click="layout.center = 'both'">
      Voir le détail des charges
    </Button>
  </div>
</template>
