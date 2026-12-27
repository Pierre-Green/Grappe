<script setup lang="ts">
// Gain proposé pour chaque source, à appliquer une par une ou d'un coup.
import { computed } from "vue";
import { Button } from "@/components/ui/button";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { formatDb } from "@/lib/format";
import { useGains } from "../../composables/useGains";
import { useProjectContext } from "../../context";

const { scene } = useProjectContext().project;
const { rows, applyAll } = useGains();
const pending = computed(() => rows.value.filter((r) => r.pending).length);
</script>

<template>
  <section v-if="scene" class="flex flex-col gap-2">
    <div class="flex items-center justify-between">
      <h2 class="flex items-center text-sm font-semibold">
        Gains
        <InfoTip text="Le gain qui amène chaque source au niveau de la target dans la zone où elle est la plus forte, de 1 à 4 kHz, en comptant ce que les autres y envoient déjà. La grappe principale de la façade sert de référence. Les subs ne sont pas réglés. Vérifie la réserve d'une source réglée plus haut que la façade." />
      </h2>
      <Button v-if="pending > 1" size="xs" variant="outline" @click="applyAll">Tout appliquer</Button>
    </div>
    <p v-if="!scene.target" class="text-xs text-muted-foreground">Choisis une target pour obtenir les gains proposés.</p>
    <p v-else-if="rows.length < 2" class="text-xs text-muted-foreground">
      Il faut au moins deux sources actives, subs non compris : les gains se règlent les uns par rapport aux autres.
    </p>
    <ul v-else class="flex flex-col gap-1 text-xs tabular-nums">
      <li v-for="r in rows" :key="r.id" class="flex min-h-6 items-center gap-2">
        <span class="min-w-0 flex-1 truncate">{{ r.name }}</span>
        <template v-if="r.pending">
          <span class="text-muted-foreground">{{ formatDb(r.currentDb) }} →</span>
          <span class="font-medium">{{ formatDb(r.gainDb!) }}</span>
          <Button size="xs" variant="outline" :aria-label="`Appliquer à ${r.name}`" @click="r.apply">Appliquer</Button>
        </template>
        <span v-else class="text-muted-foreground">
          <template v-if="r.status === 'reference'">{{ formatDb(r.currentDb) }}, référence</template>
          <template v-else-if="r.status === 'proposed'">{{ formatDb(r.currentDb) }}, au bon niveau</template>
          <template v-else-if="r.status === 'covered'">zone déjà couverte par les autres</template>
          <template v-else>n'est la plus forte nulle part</template>
        </span>
      </li>
    </ul>
  </section>
</template>
