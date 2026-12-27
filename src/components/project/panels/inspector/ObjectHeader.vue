<script setup lang="ts">
// Nom de l'objet choisi, copie et retrait.
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { Target } from "../../composables/useProject";
import { useProjectContext } from "../../context";

defineProps<{ target: Target }>();
const name = defineModel<string>({ required: true });
const { project } = useProjectContext();
</script>

<template>
  <div class="flex items-center gap-1">
    <Input v-model="name" aria-label="Nom" class="min-w-0 flex-1 font-medium" />
    <Button size="xs" variant="ghost" @click="project.layers.duplicate([target.id])">Dupliquer</Button>
    <Button size="xs" variant="ghost" class="text-destructive" @click="project.layers.remove([target.id])">Retirer</Button>
  </div>
</template>
