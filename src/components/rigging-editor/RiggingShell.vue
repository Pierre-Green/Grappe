<script setup lang="ts">
// La fenêtre d'une pièce d'accroche : son plan ou son montage, et ses cotes à droite.
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import PartHeader from "@/components/part-editor/PartHeader.vue";
import type { RiggingDocument } from "./useRiggingDocument";

const { document: doc } = defineProps<{ document: RiggingDocument }>();
const mode = defineModel<"plan" | "mounted">("mode", { required: true });
const { draft, readonly, status, error } = doc;
</script>

<template>
  <div class="flex h-full flex-col">
    <PartHeader :name="draft?.name ?? 'Accroche'" :status="status" :readonly="readonly" @duplicate="doc.duplicate" />
    <div class="flex min-h-0 flex-1">
      <div class="relative min-w-0 flex-1">
        <template v-if="draft"><slot name="view" /></template>
        <div class="absolute top-3 left-3 flex items-center gap-2">
          <SegmentedControl
            v-model="mode" label="Vue" class="border border-border"
            :options="[{ value: 'plan', label: 'Plan' }, { value: 'mounted', label: 'Montée' }]"
          />
          <slot v-if="mode === 'mounted'" name="mounting" />
        </div>
        <p v-if="error" role="alert" class="absolute top-3 right-3 max-w-sm rounded-lg border border-destructive/40 bg-card p-2.5 text-xs text-destructive">
          {{ error }}
        </p>
      </div>
      <aside v-if="draft" class="flex w-96 shrink-0 flex-col gap-4 overflow-y-auto border-l border-border bg-card p-4 text-sm">
        <slot name="form" />
      </aside>
    </div>
  </div>
</template>
