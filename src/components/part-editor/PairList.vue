<script setup lang="ts" generic="T extends { speakerModelId: string; flown: boolean; stacked: boolean }">
// Les enceintes citées une par une : elles passent avant les attaches.
import { computed } from "vue";
import { XIcon } from "@lucide/vue";
import { Checkbox } from "@/components/ui/checkbox";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useSpeakerModelsStore } from "@/stores/library";

const props = defineProps<{ list: T[]; readonly: boolean; make: (speakerModelId: string) => T }>();
const speakers = useSpeakerModelsStore();
const name = (id: string) => speakers.items.find((s) => s.id === id)?.name ?? "Enceinte absente de la bibliothèque";
const others = computed(() => speakers.items.filter((s) => !props.list.some((p) => p.speakerModelId === s.id)));
</script>

<template>
  <div class="flex flex-col gap-2">
    <div v-for="(p, i) in list" :key="p.speakerModelId" class="flex flex-col gap-2 rounded-lg border border-border p-2.5">
      <div class="flex items-center gap-2 text-sm">
        <span class="min-w-0 flex-1 truncate font-medium">{{ name(p.speakerModelId) }}</span>
        <button
          v-if="!readonly" type="button" class="rounded p-0.5 text-muted-foreground hover:text-destructive"
          :aria-label="`Retirer ${name(p.speakerModelId)}`" @click="list.splice(i, 1)"
        >
          <XIcon class="size-3.5" />
        </button>
      </div>
      <div class="flex gap-4 text-xs">
        <label class="flex items-center gap-2"><Checkbox v-model="p.flown" />En vol</label>
        <label class="flex items-center gap-2"><Checkbox v-model="p.stacked" />En stack</label>
      </div>
      <slot :pair="p" />
    </div>
    <Select v-if="!readonly && others.length > 0" :model-value="''" @update:model-value="$event && list.push(make(String($event)))">
      <SelectTrigger class="w-full" size="sm"><SelectValue placeholder="+ Citer une enceinte" /></SelectTrigger>
      <SelectContent><SelectItem v-for="s in others" :key="s.id" :value="s.id">{{ s.name }}</SelectItem></SelectContent>
    </Select>
  </div>
</template>
