<script setup lang="ts">
// Le matériau du sol ou d'un objet, et ce qui ne va pas avec celui du projet.
import { computed } from "vue";
import { Select, SelectContent, SelectGroup, SelectItem, SelectLabel, SelectTrigger, SelectValue } from "@/components/ui/select";
import { FAMILIES } from "@/lib/materials";
import { useProjectContext } from "../context";

defineProps<{ label: string; none: string }>();
const id = defineModel<string | null>({ required: true });
const NONE = "none";
const { project } = useProjectContext();
const materials = computed(() => project.catalog.materials.value);
const groups = computed(() =>
  FAMILIES.map((f) => ({ ...f, items: materials.value.filter((m) => m.family === f.value) })).filter((g) => g.items.length > 0),
);
const missing = computed(() => id.value !== null && !materials.value.some((m) => m.id === id.value));
/** Le projet a sa copie : la modifier dans la bibliothèque ne le change pas. */
const differs = computed(() => project.differences.value.some((d) => d.id === id.value));
</script>

<template>
  <Select :model-value="id ?? NONE" @update:model-value="id = $event === NONE ? null : String($event)">
    <SelectTrigger class="w-full" :aria-label="label"><SelectValue placeholder="Matériau supprimé" /></SelectTrigger>
    <SelectContent>
      <SelectItem :value="NONE">{{ none }}</SelectItem>
      <SelectGroup v-for="g in groups" :key="g.value">
        <SelectLabel>{{ g.label }}</SelectLabel>
        <SelectItem v-for="m in g.items" :key="m.id" :value="m.id">{{ m.name }}</SelectItem>
      </SelectGroup>
    </SelectContent>
  </Select>
  <p v-if="missing" role="alert" class="text-xs text-destructive">Ce matériau n'est plus dans la bibliothèque : choisis-en un autre.</p>
  <p v-else-if="differs" class="text-xs text-muted-foreground">
    La bibliothèque a une autre version de ce matériau.
    <button class="text-primary hover:underline" @click="project.updateEquipment([id!])">Mettre à jour</button>
  </p>
</template>
