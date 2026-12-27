<script setup lang="ts">
// Envoyer une pièce, et d'autres avec elle si besoin, dans un seul fichier.
import { computed, ref, watch } from "vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { api } from "@/lib/api";
import type { PartKey } from "@/lib/types";
import { FAMILY } from "./families";

type Listed = PartKey & { name: string };
/** `others` : les autres pièces de la bibliothèque. */
const props = defineProps<{ part: Listed | null; others: Listed[]; bar?: string }>();
const emit = defineEmits<{ close: []; sent: [path: string] }>();

const checked = ref(new Set<string>());
const busy = ref(false);
const error = ref<string | null>(null);
const open = computed({ get: () => props.part !== null, set: (v) => !v && emit("close") });
watch(() => props.part, () => {
  checked.value = new Set();
  error.value = null;
});
const all = computed(() => props.others.every((o) => checked.value.has(o.id)));
const toggleAll = () => (checked.value = new Set(all.value ? [] : props.others.map((o) => o.id)));
function toggle(id: string) {
  const next = new Set(checked.value);
  if (!next.delete(id)) next.add(id);
  checked.value = next;
}

async function send() {
  const part = props.part!;
  busy.value = true;
  error.value = null;
  try {
    const keys = [part, ...props.others.filter((o) => checked.value.has(o.id))].map(({ kind, id }) => ({ kind, id }));
    const path = await api.sendParts(keys, part.name);
    if (path) emit("sent", path);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="sm:max-w-lg">
      <DialogHeader>
        <DialogTitle>Envoyer {{ part?.name }}</DialogTitle>
        <DialogDescription>
          Un seul fichier <code>.grain</code>, à joindre à un message. Une enceinte y va avec son modèle 3D et toutes ses mesures.
          <template v-if="bar">Sa barre, {{ bar }}, part avec lui.</template>
        </DialogDescription>
      </DialogHeader>
      <div v-if="others.length > 0" class="flex flex-col gap-1 text-sm">
        <div class="flex items-center justify-between">
          <h3 class="text-xs font-semibold text-muted-foreground">Ajouter au même fichier</h3>
          <Button variant="ghost" size="sm" @click="toggleAll">{{ all ? "Tout décocher" : "Tout cocher" }}</Button>
        </div>
        <ul class="max-h-64 overflow-y-auto">
          <li v-for="o in others" :key="o.id">
            <label class="flex items-center gap-2 rounded-md px-1 py-1.5 hover:bg-accent">
              <Checkbox :model-value="checked.has(o.id)" @update:model-value="toggle(o.id)" />
              <span class="min-w-0 flex-1 truncate">{{ o.name }}</span>
              <span class="text-xs text-muted-foreground">{{ FAMILY[o.kind] }}</span>
            </label>
          </li>
        </ul>
      </div>
      <p v-if="error" role="alert" class="text-xs wrap-anywhere text-destructive">{{ error }}</p>
      <div class="flex justify-end gap-2">
        <Button variant="outline" @click="open = false">Annuler</Button>
        <Button :disabled="busy" @click="send">{{ busy ? "Écriture…" : "Enregistrer le fichier…" }}</Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
