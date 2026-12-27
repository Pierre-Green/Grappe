<script setup lang="ts">
// Les GLL des constructeurs, en ligne. En choisir un le télécharge, puis la suite est la même
// que pour un fichier de l'ordinateur (`GllDialog`).
import { computed, onScopeDispose, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { useOnlineGll } from "@/composables/useOnlineGll";
import { api } from "@/lib/api";
import type { GllContent, OnlineBrand, OnlineFile } from "@/lib/types";

const open = defineModel<boolean>("open", { required: true });
const emit = defineEmits<{ opened: [content: GllContent] }>();

const { brands, loading, error, refresh } = useOnlineGll();
const search = ref("");
const failure = ref<string | null>(null);
const fetching = ref<string | null>(null);
const progress = ref(0);
const heard = listen<number>("gll-progress", ({ payload }) => (progress.value = payload));
onScopeDispose(() => void heard.then((stop) => stop()));

watch(open, (now) => {
  if (!now) return;
  [search.value, failure.value] = ["", null];
  void refresh(true);
}, { immediate: true });

const shown = computed(() => {
  const words = search.value.toLowerCase().split(/\s+/).filter(Boolean);
  const kept = (b: OnlineBrand) => b.files.filter((f) => words.every((w) => `${b.name} ${f.name}`.toLowerCase().includes(w)));
  // Ce qui a changé d'abord.
  const late = (f: OnlineFile) => Number(f.status !== "outdated");
  return brands.value.map((b) => ({ ...b, files: kept(b).sort((x, y) => late(x) - late(y)) })).filter((b) => b.files.length > 0);
});
const size = (bytes: number) => `${Math.max(0.1, bytes / 1e6).toLocaleString("fr", { maximumFractionDigits: bytes < 1e7 ? 1 : 0 })} Mo`;
const ACTIONS = { new: "Télécharger", imported: "Reprendre", outdated: "Mettre à jour" };

async function take(brand: OnlineBrand, file: OnlineFile) {
  const key = `${brand.id}/${file.id}`;
  [failure.value, progress.value, fetching.value] = [null, 0, key];
  try {
    const content = await api.openOnlineGll(brand.id, file.id);
    // Fermée pendant le téléchargement : on n'en veut plus.
    if (!open.value) return void api.closeGll(content.ticket);
    open.value = false;
    emit("opened", content);
  } catch (e) {
    failure.value = String(e);
  } finally {
    fetching.value = null;
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>GLL en ligne</DialogTitle>
        <DialogDescription>Les fichiers des constructeurs fournis avec cette version de Grappe. Tu choisis ensuite quoi en importer.</DialogDescription>
      </DialogHeader>
      <div v-if="error" class="flex items-center gap-3 rounded-lg border border-border p-3 text-sm">
        <p role="alert" class="min-w-0 flex-1 wrap-anywhere">La liste ne se charge pas : {{ error }}. Le reste de Grappe marche sans.</p>
        <Button size="sm" variant="outline" :disabled="loading" @click="refresh(true)">Réessayer</Button>
      </div>
      <p v-else-if="loading && brands.length === 0" role="status" class="py-6 text-center text-sm text-muted-foreground">Lecture de la liste…</p>
      <p v-else-if="brands.length === 0" class="py-6 text-center text-sm text-muted-foreground">
        Aucun GLL n'est encore proposé avec cette version. Tu peux toujours en importer un de ton ordinateur.
      </p>
      <template v-if="brands.length > 0">
        <Input v-model="search" type="search" placeholder="Chercher un GLL" aria-label="Chercher dans les GLL en ligne" />
        <div class="flex max-h-[28rem] flex-col gap-4 overflow-y-auto">
          <section v-for="b in shown" :key="b.id" :aria-label="b.name">
            <h3 class="mb-1 flex items-baseline gap-2 px-1 text-sm font-medium">{{ b.name }}<span class="text-xs font-normal text-muted-foreground">version {{ b.version }}</span></h3>
            <ul class="divide-y divide-border rounded-lg border border-border">
              <li v-for="f in b.files" :key="f.id" class="flex items-center gap-3 px-3 py-1.5 text-sm">
                <span class="min-w-0 flex-1">
                  <span class="block truncate" :title="f.name">{{ f.name }}</span>
                  <span class="block text-xs text-muted-foreground">
                    {{ size(f.bytes) }}<template v-if="f.status === 'imported'"> · déjà importé</template>
                    <span v-else-if="f.status === 'outdated'" class="text-status-warn"> · nouvelle version</span>
                  </span>
                </span>
                <span v-if="fetching === `${b.id}/${f.id}`" role="status" class="text-xs text-muted-foreground tabular-nums">
                  {{ progress < 1 ? `Téléchargement ${Math.round(progress * 100)} %` : "Lecture…" }}
                </span>
                <Button v-else size="xs" :variant="f.status === 'outdated' ? 'default' : 'outline'" :disabled="fetching !== null" :aria-label="`${ACTIONS[f.status]} ${f.name}`" @click="take(b, f)">
                  {{ ACTIONS[f.status] }}
                </Button>
              </li>
            </ul>
          </section>
          <p v-if="shown.length === 0" class="px-1 text-xs text-muted-foreground">Rien ne correspond.</p>
        </div>
      </template>
      <p v-if="failure" role="alert" class="text-xs wrap-anywhere text-destructive">{{ failure }}</p>
    </DialogContent>
  </Dialog>
</template>
