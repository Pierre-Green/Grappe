<script setup lang="ts">
// Le plafond d'une surface : tenu ou non, une fois les filtres en place.
import { computed } from "vue";
import { decimal, formatDb, formatHz } from "@/lib/format";
import type { CapReport } from "@/lib/types";
import { useProjectContext } from "../../context";

const props = defineProps<{ cap: CapReport }>();
const { scene } = useProjectContext().project;
const name = computed(() => scene.value?.surfaces.find((s) => s.id === props.cap.surfaceId)?.name ?? "");
</script>

<template>
  <div class="rounded-md border border-border p-2 text-xs">
    <p :class="cap.controlled.db > 0.05 ? 'text-status-warn' : 'text-status-ok'">
      {{ name }}, plafond {{ formatDb(cap.limitDb) }} :
      <template v-if="cap.controlled.db > 0.05">
        dépassé de {{ decimal(cap.controlled.db) }} dB à {{ formatHz(cap.controlled.frequencyHz) }}
      </template>
      <template v-else>tenu</template>
    </p>
    <p v-if="cap.below.db > 0.05" class="mt-1 text-muted-foreground">
      Plus bas, {{ decimal(cap.below.db) }} dB de trop à {{ formatHz(cap.below.frequencyHz) }} : hors de portée des
      filtres, à régler par le placement.
    </p>
  </div>
</template>
