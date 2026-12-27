<script setup lang="ts">
// Bibliothèque de targets : les groupes à gauche, leurs courbes au centre. Un
// groupe à soi s'enregistre de lui-même ; ceux livrés se dupliquent.
import { computed, ref, watch } from "vue";
import ConfirmButton from "@/components/common/ConfirmButton.vue";
import GroupedList from "@/components/common/GroupedList.vue";
import NumField from "@/components/common/NumField.vue";
import SaveStatus from "@/components/common/SaveStatus.vue";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { useLibraryDraft } from "@/composables/useLibraryDraft";
import { formatHz } from "@/lib/format";
import { plain } from "@/lib/objects";
import { confirmDelete, type MenuItem } from "@/lib/menu";
import type { TargetCurve, TargetGroup } from "@/lib/types";
import { useBuiltinsStore } from "@/stores/builtins";
import { useTargetsStore } from "@/stores/library";
import CurveChart from "./CurveChart.vue";

const BANDS_HZ = [31.5, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

const store = useTargetsStore();
const builtins = useBuiltinsStore();
const { draft, readonly, status, error, open, add, duplicate, remove } = useLibraryDraft(
  store,
  builtins.isTarget,
  builtins.fetchOnce,
);

const selected = ref(0);
watch(() => draft.value?.id, () => (selected.value = 0));
const curve = computed<TargetCurve | undefined>(() => draft.value?.curves[selected.value]);

const groups = computed(() => {
  const line = (g: TargetGroup) => ({ id: g.id, name: g.name, hint: g.curves.map((c) => c.levelDba).join(" / ") + " dB(A)" });
  const [shipped, mine] = [true, false].map((b) => store.items.filter((g) => builtins.isTarget(g.id) === b).map(line));
  return [{ label: "Mes targets", items: mine }, { label: "Livrées avec le logiciel", items: shipped }];
});
const select = (id: string) => void open(store.items.find((g) => g.id === id));
const menu = (id: string): MenuItem[] => [
  { label: "Dupliquer", run: () => void duplicate(id) },
  ...(builtins.isTarget(id) ? [] : [confirmDelete(() => void remove(id))]),
];

const create = () =>
  add({
    id: crypto.randomUUID(),
    name: "Nouveau groupe",
    curves: [{ levelDba: 100, points: BANDS_HZ.map((frequencyHz) => ({ frequencyHz, gainDb: 0 })) }],
  });

/** Même forme que la courbe choisie, 5 dB au-dessus de la plus forte. */
function addCurve() {
  if (!draft.value || !curve.value) return;
  const levelDba = Math.min(140, Math.max(...draft.value.curves.map((c) => c.levelDba)) + 5);
  draft.value.curves.push({ ...plain(curve.value), levelDba });
  selected.value = draft.value.curves.length - 1;
}
function removeCurve() {
  if (!draft.value || draft.value.curves.length < 2) return;
  draft.value.curves.splice(selected.value, 1);
  selected.value = 0;
}
</script>

<template>
  <div class="flex h-full">
    <aside class="flex w-72 shrink-0 flex-col gap-1 overflow-y-auto border-r border-border bg-card p-4">
      <div class="mb-2 flex items-center justify-between">
        <h2 class="flex items-center text-sm font-semibold">
          Groupes de targets
          <InfoTip text="Un groupe par style, avec une courbe par niveau d'écoute. Choisis ensuite un groupe dans les réglages d'un projet." />
        </h2>
        <Button size="sm" variant="outline" @click="create">+ Nouveau</Button>
      </div>
      <GroupedList :groups="groups" :selected="draft?.id ?? null" :menu="menu" class="-mx-2" @select="select" />
    </aside>

    <div class="min-w-0 flex-1 overflow-y-auto p-6">
      <p v-if="error" role="alert" class="mb-3 text-sm text-destructive">{{ error }}</p>
      <div v-if="draft" class="flex max-w-4xl flex-col gap-4">
        <div class="flex items-end gap-3">
          <div class="flex w-72 flex-col gap-1">
            <Label for="target-name" class="text-xs text-muted-foreground">Nom</Label>
            <Input id="target-name" v-model="draft.name" :disabled="readonly" />
          </div>
          <SaveStatus v-if="!readonly" :status="status" class="pb-2" />
          <div class="ml-auto flex items-center gap-2">
            <Button size="sm" variant="outline" @click="duplicate()">Dupliquer</Button>
            <ConfirmButton v-if="!readonly" :key="draft.id" question="Supprimer définitivement" @confirm="remove()" />
          </div>
        </div>
        <p v-if="readonly" class="rounded-md border border-border p-2.5 text-xs text-muted-foreground">
          Point de départ livré avec le logiciel : des valeurs indicatives, ni une mesure ni une norme.
          Duplique-le pour l'ajuster à ton goût.
        </p>

        <div class="rounded-lg border border-border bg-card p-3">
          <CurveChart
            :curves="draft.curves" :selected="selected" :readonly="readonly"
            @select="selected = $event"
            @change="(i, db) => curve && (curve.points[i].gainDb = db)"
          />
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <Button
            v-for="(c, i) in draft.curves" :key="i" size="sm"
            :variant="i === selected ? 'default' : 'outline'" :aria-pressed="i === selected"
            @click="selected = i"
          >
            {{ c.levelDba }} dB(A)
          </Button>
          <template v-if="!readonly">
            <Button size="sm" variant="ghost" @click="addCurve">+ Niveau</Button>
            <Button size="sm" variant="ghost" class="ml-auto" :disabled="draft.curves.length < 2" @click="removeCurve">
              Retirer ce niveau
            </Button>
          </template>
        </div>

        <fieldset v-if="curve" :disabled="readonly" class="grid grid-cols-6 gap-2">
          <NumField v-model="curve.levelDba" label="Niveau, dB(A)" :step="1" :min="30" :max="140" />
          <NumField
            v-for="p in curve.points" :key="p.frequencyHz" v-model="p.gainDb"
            :label="formatHz(p.frequencyHz)" unit="dB" :min="-60" :max="60"
          />
        </fieldset>
        <p class="text-xs text-muted-foreground">
          Seule la forme compte : la courbe est calée sur son niveau en dB(A). Entre deux niveaux, la target est
          interpolée ; au-delà, la plus proche glisse d'un bloc.
        </p>
      </div>
    </div>
  </div>
</template>
