<script setup lang="ts">
// Rappel du gain proposé, sous les réglages d'une source.
import { computed } from "vue";
import { Button } from "@/components/ui/button";
import { formatDb } from "@/lib/format";
import { useGains } from "../../composables/useGains";

const props = defineProps<{ id: string }>();
const { rows } = useGains();
const row = computed(() => rows.value.find((r) => r.id === props.id && r.pending));
</script>

<template>
  <p v-if="row" class="flex items-center justify-between gap-2 text-xs">
    <span>Gain proposé pour suivre la target : <span class="font-medium">{{ formatDb(row.gainDb!) }}</span></span>
    <Button size="xs" variant="outline" @click="row.apply">Appliquer</Button>
  </p>
</template>
