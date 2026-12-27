<script setup lang="ts">
// Les morceaux à écouter dans la salle. Un projet les cite, sans emporter leurs fichiers.
import { onMounted, onUnmounted, ref } from "vue";
import { Pause, Play } from "@lucide/vue";
import ConfirmButton from "@/components/common/ConfirmButton.vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { api } from "@/lib/api";
import { decimal, formatDuration } from "@/lib/format";
import type { Sound } from "@/lib/types";
import { useSoundsStore } from "@/stores/library";

const PREVIEW_DB = -12;

const store = useSoundsStore();
const loaded = ref(false);
const failure = ref<string | null>(null);
async function attempt(job: () => Promise<unknown>) {
  failure.value = null;
  await job().catch((e) => (failure.value = String(e)));
}

const add = () =>
  attempt(async () => {
    const { problems } = await api.importSounds();
    await store.fetchAll();
    if (problems.length > 0) failure.value = problems.join(" · ");
  });
function rename(sound: Sound, name: string) {
  if (name.trim() && name !== sound.name) void attempt(() => store.save({ ...sound, name: name.trim() }));
}

/** Le son qu'on écoute, et son lecteur dès qu'il est ouvert. */
const played = ref<string | null>(null);
let player: number | null = null;
function silence() {
  if (player !== null) void api.closePlayer(player);
  player = null;
  played.value = null;
}
function preview(id: string) {
  const again = played.value === id;
  silence();
  if (again) return;
  played.value = id;
  void attempt(async () => {
    try {
      const mine = await api.openPlayer();
      // Arrêté, ou passé à un autre, entre-temps.
      if (played.value !== id) return void api.closePlayer(mine);
      // Rust ne garde que le dernier ouvert.
      if (player !== null && player > mine) return;
      player = mine;
      await api.setPlayerMix(mine, { playing: true, original: true, leveled: false, volumeDb: PREVIEW_DB });
      await api.setPlayerSound(mine, id);
    } catch (e) {
      if (played.value === id) silence();
      throw e;
    }
  });
}
function remove(id: string) {
  if (played.value === id) silence();
  void attempt(() => store.remove(id));
}

const facts = (s: Sound) =>
  `${s.format.toUpperCase()}, ${formatDuration(s.durationS)}, ${decimal(s.sampleRateHz / 1000)} kHz, ${s.channels === 1 ? "mono" : s.channels === 2 ? "stéréo" : `${s.channels} voies`}, ${decimal(s.sizeBytes / 1e6)} Mo`;

onMounted(async () => {
  await attempt(store.fetchAll);
  loaded.value = true;
});
onUnmounted(silence);
</script>

<template>
  <div class="h-full overflow-y-auto">
    <div class="mx-auto flex max-w-3xl flex-col gap-4 p-6">
      <div class="flex items-center justify-between gap-4">
        <p class="text-sm text-muted-foreground">Les morceaux à écouter dans la salle : WAV, AIFF, FLAC ou MP3.</p>
        <Button @click="add">Ajouter des sons…</Button>
      </div>
      <p v-if="failure" role="alert" class="text-sm wrap-anywhere text-destructive">{{ failure }}</p>
      <ul v-if="store.items.length > 0" class="divide-y divide-border rounded-lg border border-border bg-card">
        <li v-for="s in store.items" :key="s.id" class="flex items-center gap-3 px-3 py-2">
          <Button size="sm" variant="outline" :aria-label="played === s.id ? `Arrêter ${s.name}` : `Écouter ${s.name}`" @click="preview(s.id)">
            <Pause v-if="played === s.id" /><Play v-else />
          </Button>
          <Input :model-value="s.name" :aria-label="`Nom de ${s.name}`" class="min-w-0 flex-1" @change="rename(s, ($event.target as HTMLInputElement).value)" />
          <span class="shrink-0 text-xs text-muted-foreground tabular-nums">{{ facts(s) }}</span>
          <ConfirmButton question="Supprimer définitivement" @confirm="remove(s.id)" />
        </li>
      </ul>
      <p v-else-if="loaded" class="text-sm text-muted-foreground">Aucun son pour l'instant.</p>
      <p class="text-xs text-muted-foreground">
        Un projet retient quels sons il utilise, sans en garder de copie. Sur un autre ordinateur, il faut y ajouter les mêmes fichiers pour les écouter.
      </p>
    </div>
  </div>
</template>
