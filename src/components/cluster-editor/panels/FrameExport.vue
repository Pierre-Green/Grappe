<script setup lang="ts">
// Efforts sur le cadre de chaque boîte, pour la grappe telle qu'éditée.
import { ref } from "vue";
import { Button } from "@/components/ui/button";
import { useCatalog } from "@/composables/useCatalog";
import { api } from "@/lib/api";
import { exportFileName } from "@/lib/format";
import { useEditor } from "../context";

const { placed, result } = useEditor();
const { equipment } = useCatalog();
const message = ref<{ text: string; failed: boolean } | null>(null);

async function run() {
  message.value = null;
  try {
    const path = await api.exportFrameJson(placed.value, equipment(), exportFileName("cadre", placed.value.name));
    message.value = path ? { text: `Exporté : ${path}`, failed: false } : null;
  } catch (e) {
    message.value = { text: String(e), failed: true };
  }
}
</script>

<template>
  <Button variant="outline" size="sm" :disabled="!result.result.value" @click="run">
    Exporter les efforts cadre (Ansys)
  </Button>
  <p v-if="message" class="text-xs break-all" :class="message.failed ? 'text-destructive' : 'text-muted-foreground'">
    {{ message.text }}
  </p>
</template>
