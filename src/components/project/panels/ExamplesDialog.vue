<script setup lang="ts">
// Les projets d'exemple, en ligne. On en enregistre une copie où l'on veut, et elle s'ouvre comme
// n'importe quel projet.
import { onScopeDispose, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { api } from "@/lib/api";
import { formatMegabytes } from "@/lib/format";
import type { ExampleProject } from "@/lib/types";
import { useProjectContext } from "../context";

const open = defineModel<boolean>("open", { required: true });
const { project } = useProjectContext();

const list = ref<ExampleProject[]>([]);
const state = ref<"loading" | "ready" | "failed">("loading");
const error = ref<string | null>(null);

async function load() {
  state.value = "loading";
  error.value = null;
  try {
    list.value = await api.listExamples();
    state.value = "ready";
  } catch (e) {
    error.value = String(e);
    state.value = "failed";
  }
}
watch(open, (now) => now && void load());

const taking = ref<string | null>(null);
const progress = ref(0);
const heard = listen<number>("example-progress", ({ payload }) => (progress.value = payload));
onScopeDispose(() => void heard.then((stop) => stop()));

async function take(example: ExampleProject) {
  if (taking.value) return;
  [taking.value, progress.value, error.value] = [example.id, 0, null];
  try {
    await api.downloadExample(example.id);
    // Fermée pendant le téléchargement : on n'en veut plus.
    if (!open.value) return;
    const file = await project.destination(example.name);
    if (!file) return;
    await api.saveExample(file);
    open.value = false;
    await project.openFile(file);
  } catch (e) {
    error.value = String(e);
  } finally {
    taking.value = null;
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>Projets d'exemple</DialogTitle>
        <DialogDescription>Tu choisis où enregistrer ta copie, puis elle s'ouvre comme un projet à toi.</DialogDescription>
      </DialogHeader>
      <p v-if="state === 'loading' && list.length === 0" role="status" class="py-6 text-center text-sm text-muted-foreground">Lecture de la liste…</p>
      <p v-else-if="state === 'ready' && list.length === 0" class="py-6 text-center text-sm text-muted-foreground">Aucun exemple n'est proposé avec cette version de Grappe.</p>
      <ul v-if="list.length > 0 && state !== 'failed'" class="max-h-[60vh] divide-y divide-border overflow-y-auto rounded-lg border border-border">
        <li v-for="e in list" :key="e.id" class="flex items-center gap-4 px-3 py-3 text-sm">
          <div class="min-w-0 flex-1">
            <p class="font-medium wrap-anywhere">{{ e.name }}</p>
            <p class="text-xs text-muted-foreground">{{ e.description }}</p>
            <p v-if="e.speakers.length > 0" class="mt-0.5 text-xs text-muted-foreground">Enceintes : {{ e.speakers.join(", ") }}</p>
          </div>
          <Button size="sm" variant="outline" class="shrink-0 tabular-nums" :disabled="taking !== null" :aria-label="`Télécharger ${e.name}`" @click="take(e)">
            {{ taking === e.id ? (progress < 1 ? `${Math.round(progress * 100)} %` : "Enregistrement…") : `Télécharger (${formatMegabytes(e.bytes)})` }}
          </Button>
        </li>
      </ul>
      <div v-if="error" class="flex items-center gap-3 text-sm">
        <p role="alert" class="min-w-0 flex-1 text-xs wrap-anywhere text-destructive">{{ state === "failed" ? `La liste ne se charge pas : ${error}.` : error }}</p>
        <Button v-if="state === 'failed'" size="sm" variant="outline" @click="load">Réessayer</Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
