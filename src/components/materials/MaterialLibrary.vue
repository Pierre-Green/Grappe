<script setup lang="ts">
// Bibliothèque de matériaux : de quoi sont faits les objets 3D. Un matériau à soi
// s'enregistre de lui-même ; ceux livrés se dupliquent.
import { computed, ref, watch } from "vue";
import ConfirmButton from "@/components/common/ConfirmButton.vue";
import GroupedList from "@/components/common/GroupedList.vue";
import NumField from "@/components/common/NumField.vue";
import SaveStatus from "@/components/common/SaveStatus.vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import { Button } from "@/components/ui/button";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useLibraryDraft } from "@/composables/useLibraryDraft";
import { formatHz } from "@/lib/format";
import { BASES, FAMILIES, familyLabel, SURFACE_BANDS_HZ } from "@/lib/materials";
import { confirmDelete, type MenuItem } from "@/lib/menu";
import type { Material, Matter } from "@/lib/types";
import { useBuiltinsStore } from "@/stores/builtins";
import { useMaterialsStore } from "@/stores/library";
import WallLoss from "./WallLoss.vue";

const store = useMaterialsStore();
const builtins = useBuiltinsStore();
const { draft, readonly, status, error, open, add, duplicate, remove } = useLibraryDraft(store, builtins.isMaterial, builtins.fetchOnce);

const groups = computed(() => {
  const line = (m: Material) => ({ id: m.id, name: m.name });
  const shipped = store.items.filter((m) => builtins.isMaterial(m.id));
  return [
    { label: "Mes matériaux", items: store.items.filter((m) => !builtins.isMaterial(m.id)).map((m) => ({ ...line(m), hint: familyLabel(m.family) })) },
    ...FAMILIES.map((f) => ({ label: f.label, items: shipped.filter((m) => m.family === f.value).map(line) })),
  ];
});
const select = (id: string) => void open(store.items.find((m) => m.id === id));
const menu = (id: string): MenuItem[] => [
  { label: "Dupliquer", run: () => void duplicate(id) },
  ...(builtins.isMaterial(id) ? [] : [confirmDelete(() => void remove(id))]),
];
const create = () =>
  add({
    id: crypto.randomUUID(), name: "Nouveau matériau", family: "other",
    matter: { densityKgM3: 1000, thicknessMm: 20, kind: "solid", soundSpeedMS: 2500, lossFactor: 0.01 },
    absorption: SURFACE_BANDS_HZ.map(() => 0.05), scattering: SURFACE_BANDS_HZ.map(() => 0.05), basis: "estimated", note: "",
  });

type Kind = Matter["kind"] | "unknown";
const KINDS: { value: Kind; label: string }[] = [
  { value: "solid", label: "Solide" }, { value: "porous", label: "Poreux" }, { value: "unknown", label: "Inconnue" },
];
/** Une nature qu'on quitte ne se garde pas : ses valeurs ne veulent rien dire dans l'autre. */
const kind = computed<Kind>({
  get: () => draft.value?.matter?.kind ?? "unknown",
  set(value) {
    if (!draft.value || value === kind.value) return;
    const { densityKgM3, thicknessMm } = draft.value.matter ?? { densityKgM3: 1000, thicknessMm: 20 };
    draft.value.matter =
      value === "unknown" ? null
      : value === "solid" ? { densityKgM3, thicknessMm, kind: "solid", soundSpeedMS: 2500, lossFactor: 0.01 }
      : { densityKgM3, thicknessMm, kind: "porous", flowResistivity: 15000 };
  },
});

/** Pour essayer une épaisseur, même sur un matériau livré. */
const tried = ref(0);
watch([() => draft.value?.id, () => draft.value?.matter?.thicknessMm], () => (tried.value = draft.value?.matter?.thicknessMm ?? 0), { immediate: true });
const SURFACES = [
  { key: "absorption", label: "Absorption", tip: "Part de l'énergie qui ne revient pas dans la salle, de 0 à 1. Ce qui traverse en fait partie." },
  { key: "scattering", label: "Diffusion", tip: "Part de l'énergie renvoyée dans tous les sens plutôt que comme dans un miroir, de 0 à 1." },
] as const;
</script>

<template>
  <div class="flex h-full">
    <aside class="flex w-72 shrink-0 flex-col gap-1 overflow-y-auto border-r border-border bg-card p-4">
      <div class="mb-2 flex items-center justify-between">
        <h2 class="flex items-center text-sm font-semibold">
          Matériaux
          <InfoTip text="De quoi sont faits les murs, les bâtiments, le sol. Choisis ensuite un matériau dans les réglages d'un modèle 3D." />
        </h2>
        <Button size="sm" variant="outline" @click="create">+ Nouveau</Button>
      </div>
      <GroupedList :groups="groups" :selected="draft?.id ?? null" :menu="menu" class="-mx-2" @select="select" />
    </aside>

    <div class="min-w-0 flex-1 overflow-y-auto p-6">
      <p v-if="error" role="alert" class="mb-3 text-sm text-destructive">{{ error }}</p>
      <div v-if="draft" class="flex max-w-3xl flex-col gap-6">
        <div class="flex items-end gap-3">
          <div class="flex w-64 flex-col gap-1">
            <Label for="material-name" class="text-xs text-muted-foreground">Nom</Label>
            <Input id="material-name" v-model="draft.name" :disabled="readonly" />
          </div>
          <div class="flex w-44 flex-col gap-1">
            <Label class="text-xs text-muted-foreground">Famille</Label>
            <Select v-model="draft.family" :disabled="readonly">
              <SelectTrigger class="w-full" aria-label="Famille"><SelectValue /></SelectTrigger>
              <SelectContent><SelectItem v-for="f in FAMILIES" :key="f.value" :value="f.value">{{ f.label }}</SelectItem></SelectContent>
            </Select>
          </div>
          <SaveStatus v-if="!readonly" :status="status" class="pb-2" />
          <div class="ml-auto flex items-center gap-2">
            <Button size="sm" variant="outline" @click="duplicate()">Dupliquer</Button>
            <ConfirmButton v-if="!readonly" :key="draft.id" question="Supprimer définitivement" @confirm="remove()" />
          </div>
        </div>
        <p v-if="readonly" class="rounded-md border border-border p-2.5 text-xs text-muted-foreground">
          Livré avec le logiciel : des valeurs indicatives, pas une mesure. Duplique-le pour le corriger.
        </p>

        <section class="flex flex-col gap-3">
          <div class="flex items-center justify-between gap-3">
            <h3 class="flex items-center text-sm font-semibold">
              Matière
              <InfoTip text="Elle dit ce qui traverse, surtout dans le grave. L'épaisseur vient de l'objet 3D : elle peut changer d'un endroit à l'autre." />
            </h3>
            <SegmentedControl v-if="!readonly" v-model="kind" label="Nature de la matière" :options="KINDS" />
          </div>
          <template v-if="draft.matter">
            <fieldset :disabled="readonly" class="grid grid-cols-4 gap-2">
              <NumField v-model="draft.matter.densityKgM3" label="Densité" unit="kg/m³" :step="10" :min="1" :max="25000" />
              <template v-if="draft.matter.kind === 'solid'">
                <NumField v-model="draft.matter.soundSpeedMS" label="Vitesse du son" unit="m/s" :step="100" :min="50" :max="15000" tip="Dans la matière, pas dans l'air. Elle ne compte que pour une paroi épaisse." />
                <NumField v-model="draft.matter.lossFactor" label="Pertes internes" :step="0.005" :min="0" :max="1" tip="De 0, la matière sonne comme une cloche, à 1, elle étouffe tout." />
              </template>
              <NumField v-else v-model="draft.matter.flowResistivity" label="Résistance à l'air" unit="Pa·s/m²" :step="1000" :min="100" :max="100000000" tip="Une laine légère est vers 5 000, une laine dense vers 40 000, un tissu serré au-dessus de 200 000." />
              <NumField v-model="draft.matter.thicknessMm" label="Épaisseur courante" unit="mm" :step="1" :min="0.1" :max="20000" tip="Proposée pour les parois d'un objet creux. Elle se change sur chaque objet." />
            </fieldset>
            <div class="flex flex-col gap-3 rounded-lg border border-border bg-card p-3">
              <NumField v-model="tried" class="w-40" label="Essayer une épaisseur" unit="mm" :step="1" :min="0.1" :max="20000" />
              <WallLoss :matter="draft.matter" :thickness-mm="tried" />
              <p class="text-xs text-muted-foreground">Son arrivant de face sur un mur sans joint ni ouverture : un vrai mur laisse passer 5 à 10 dB de plus, parfois 20 dans l'aigu.</p>
            </div>
          </template>
          <p v-else class="text-xs text-muted-foreground">Matière inconnue : seule sa surface compte, et rien ne dit ce qui la traverse.</p>
        </section>

        <section class="flex flex-col gap-3">
          <h3 class="text-sm font-semibold">Surface</h3>
          <fieldset v-for="s in SURFACES" :key="s.key" :disabled="readonly">
            <legend class="mb-1 flex items-center text-xs font-medium">{{ s.label }}<InfoTip :text="s.tip" /></legend>
            <div class="grid grid-cols-6 gap-2">
              <NumField
                v-for="(hz, i) in SURFACE_BANDS_HZ" :key="hz" v-model="draft[s.key][i]"
                :label="formatHz(hz)" :step="0.01" :min="0" :max="1"
              />
            </div>
          </fieldset>
        </section>

        <section class="flex flex-col gap-2">
          <h3 class="text-sm font-semibold">Source des chiffres</h3>
          <p v-if="readonly" class="text-sm">{{ BASES.find((b) => b.value === draft!.basis)?.label }}. <span class="text-muted-foreground">{{ draft.note }}</span></p>
          <template v-else>
            <SegmentedControl v-model="draft.basis" class="self-start" label="Source des chiffres" :options="BASES" />
            <Input v-model="draft.note" aria-label="Note" placeholder="Fiche du fabricant, norme, hypothèse…" />
          </template>
        </section>
      </div>
    </div>
  </div>
</template>
