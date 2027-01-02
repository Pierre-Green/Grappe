<script setup lang="ts">
// Des pièces reçues. Rien n'entre dans la bibliothèque, et rien n'y est remplacé, avant
// que l'utilisateur l'ait vu et choisi.
import { computed, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { api } from "@/lib/api";
import type { IncomingPart, PartChoice, ReceivedGrain } from "@/lib/types";
import { FAMILY } from "./families";

const file = defineModel<{ path: string } | ReceivedGrain | null>("file", { required: true });
const emit = defineEmits<{ imported: [count: number] }>();

type Action = PartChoice["action"];
const found = ref<IncomingPart[]>([]);
const actions = ref<Record<string, Action>>({});
const state = ref<"reading" | "ready" | "importing">("reading");
const error = ref<string | null>(null);

const open = computed({ get: () => file.value !== null, set: (v) => !v && state.value !== "importing" && (file.value = null) });
const fileName = computed(() => file.value?.path.split(/[\\/]/).pop() ?? "");
const key = (p: IncomingPart) => `${p.kind}:${p.id}`;
const count = computed(() => found.value.filter((p) => actions.value[key(p)] !== "skip").length);
const replaced = computed(() => found.value.filter((p) => p.status === "different" && actions.value[key(p)] === "take").map((p) => p.name));

/** Pris en ligne : ce qu'on décide est retenu, jusqu'à la prochaine version. */
const online = computed(() => !!file.value && "imported" in file.value);
/** Tout garder tel quel est aussi une réponse à une mise à jour. */
const keeps = computed(() => online.value && count.value === 0 && found.value.some((p) => p.status === "different"));

watch(file, async (now) => {
  if (!now) return;
  const updated = "imported" in now ? now.imported : [];
  [found.value, actions.value, error.value, state.value] = [[], {}, null, "reading"];
  try {
    const parts = await api.previewParts(now.path);
    if (file.value !== now) return;
    // Par défaut, rien de ce qui existe n'est touché, sauf une pièce qu'on met à jour.
    const usual = { new: "take", same: "skip", different: "copy" } as const;
    actions.value = Object.fromEntries(parts.map((p) => [key(p), p.status === "different" && p.replaceable && updated.includes(p.id) ? "take" : usual[p.status]]));
    found.value = parts;
  } catch (e) {
    if (file.value === now) error.value = String(e);
  }
  if (file.value === now) state.value = "ready";
}, { immediate: true });

function options(p: IncomingPart): { value: Action; label: string }[] {
  if (p.status === "new") return [{ value: "take", label: "Ajouter" }, { value: "skip", label: "Ne pas ajouter" }];
  return [
    { value: "copy", label: "Garder les deux" },
    ...(p.replaceable ? [{ value: "take" as const, label: "Remplacer la mienne" }] : []),
    { value: "skip", label: "Garder la mienne" },
  ];
}
const list = (words: string[]) => words.join(", ").replace(/, ([^,]*)$/, " et $1");

async function run() {
  state.value = "importing";
  error.value = null;
  try {
    const choices = found.value.map(({ kind, id, ...p }): PartChoice => {
      const action = actions.value[key({ kind, id, ...p })];
      return action === "copy" ? { kind, id, action, newId: crypto.randomUUID() } : { kind, id, action };
    });
    const added = count.value;
    await api.importParts(file.value!.path, choices);
    file.value = null;
    if (added > 0) emit("imported", added);
  } catch (e) {
    error.value = String(e);
  } finally {
    state.value = "ready";
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-2xl">
      <DialogHeader>
        <DialogTitle>Importer des pièces</DialogTitle>
        <DialogDescription class="truncate">{{ fileName }}</DialogDescription>
      </DialogHeader>
      <p v-if="state === 'reading'" class="text-sm text-muted-foreground">Lecture et vérification du fichier…</p>
      <ul v-else-if="found.length > 0" class="max-h-96 divide-y divide-border overflow-y-auto rounded-lg border border-border">
        <li v-for="p in found" :key="key(p)" class="flex items-center gap-3 px-3 py-2 text-sm">
          <div class="min-w-0 flex-1">
            <p class="truncate font-medium">{{ p.name }}</p>
            <p class="text-xs text-muted-foreground">
              {{ FAMILY[p.kind] }}<template v-if="p.status === 'different'">. Tu en as une autre version : {{ list(p.parts) }}</template>
            </p>
            <p v-if="p.toConfirm" class="text-xs text-status-warn">Ses cotes n'ont pas été confirmées par son auteur.</p>
          </div>
          <span v-if="p.status === 'same'" class="shrink-0 text-xs text-muted-foreground">Tu l'as déjà</span>
          <Select v-else :model-value="actions[key(p)]" @update:model-value="actions[key(p)] = $event as Action">
            <SelectTrigger size="sm" class="w-48 shrink-0" :aria-label="`Que faire de ${p.name}`"><SelectValue /></SelectTrigger>
            <SelectContent><SelectItem v-for="o in options(p)" :key="o.value" :value="o.value">{{ o.label }}</SelectItem></SelectContent>
          </Select>
        </li>
      </ul>
      <p v-if="replaced.length > 0" class="text-xs text-status-warn">
        Ta version de {{ list(replaced) }} sera perdue. Les projets qui s'en servent gardent la leur.
      </p>
      <p v-if="error" role="alert" class="text-xs wrap-anywhere text-destructive">{{ error }}</p>
      <div class="flex justify-end gap-2">
        <Button variant="outline" :disabled="state === 'importing'" @click="open = false">{{ found.length > 0 && count === 0 && !keeps ? "Fermer" : "Annuler" }}</Button>
        <Button v-if="count > 0 || keeps" :disabled="state !== 'ready'" @click="run">{{ state === "importing" ? "Import…" : keeps ? "Garder les miennes" : `Importer (${count})` }}</Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
