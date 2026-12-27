<script setup lang="ts">
import { computed, ref } from "vue";
import NumField from "@/components/common/NumField.vue";
import FormSection from "@/components/part-editor/FormSection.vue";
import NameFields from "@/components/part-editor/NameFields.vue";
import PairTable from "@/components/part-editor/PairTable.vue";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { noEquipment } from "@/composables/useCatalog";
import { api } from "@/lib/api";
import { bumperAccepts } from "@/lib/attachments";
import { exampleCluster } from "@/lib/exampleCluster";
import { decimal } from "@/lib/format";
import { plain } from "@/lib/objects";
import type { BarSheet, BumperBarModel } from "@/lib/types";
import { useBumperBarModelsStore, useBumperModelsStore, useSpeakerModelsStore } from "@/stores/library";
import MountedView from "./MountedView.vue";
import PartPlan, { type HoleGroup, type Picked } from "./PartPlan.vue";
import RiggingShell from "./RiggingShell.vue";
import { useRiggingDocument } from "./useRiggingDocument";

const props = defineProps<{ id: string }>();
const [speakers, bumpers] = [useSpeakerModelsStore(), useBumperModelsStore()];
const document = useRiggingDocument<BumperBarModel, BarSheet>("bumperBars", useBumperBarModelsStore(), props.id, api.describeBumperBar);
const { draft, report, readonly } = document;

const mode = ref<"plan" | "mounted">("plan");
const picked = ref<Picked>(null);
const row = (key: string) =>
  computed({
    get: () => (picked.value?.key === key ? picked.value.index : null),
    set: (index) => (picked.value = index === null ? null : { key, index }),
  });
const [lifting, pins] = [row("lifting"), row("pins")];
const groups = computed((): HoleGroup[] => [
  { key: "lifting", label: "Levage", color: "--zone-lift", holes: draft.value!.geometry.pickupHoles },
  { key: "pins", label: "Patte", color: "--zone-latch", holes: draft.value!.geometry.linkPins },
]);

// --- Montage : la barre éditée sur un bumper qui l'accepte ---------------------
const nameOf = (id: string) => bumpers.items.find((b) => b.id === id)?.name ?? id;
const fits = computed(() => report.value?.fits ?? []);
const mountable = computed(() => fits.value.filter((f) => f.mounts.length > 0));
const mountedOn = ref<string | null>(null);
const fit = computed(() => mountable.value.find((f) => f.bumperId === mountedOn.value) ?? mountable.value.find((f) => f.used) ?? mountable.value[0]);
const mount = ref("0");
const position = computed(() => Math.min(Number(mount.value), (fit.value?.mounts.length ?? 1) - 1));
const positionText = (m: { flipped: boolean; centerXMm: number }) =>
  `${decimal(Math.abs(m.centerXMm), 0)} mm vers l'${m.centerXMm < 0 ? "avant" : "arrière"}${m.flipped ? ", retournée" : ""}`;
const bumper = computed(() => bumpers.items.find((b) => b.id === fit.value?.bumperId));
const cluster = computed(() => {
  const b = bumper.value;
  const speaker = b && speakers.items.find((s) => bumperAccepts(b, s, "flown"));
  return b && speaker ? exampleCluster(speaker.id, b.id, "flown", "bar", position.value) : null;
});
const equipment = computed(() => ({
  ...noEquipment(),
  // Le bumper se sert de cette barre, le temps de l'essai.
  bumpers: bumper.value ? [{ ...plain(bumper.value), bumperBarId: props.id }] : [],
  bumperBars: draft.value ? [plain(draft.value)] : [],
}));
const linkPins = computed({
  get: () => draft.value!.geometry.linkPins as [number, number][],
  set: (list) => (draft.value!.geometry.linkPins = [list[0], list[1]]),
});
</script>

<template>
  <RiggingShell v-model:mode="mode" :document="document">
    <template #view>
      <PartPlan v-if="mode === 'plan'" v-model:picked="picked" :outline="report?.outline ?? []" :groups="groups" :centre-of-gravity="draft?.mass?.cgMm" label="Plan de la barre de déport, de profil" />
      <MountedView v-else :cluster="cluster" :equipment="equipment" empty="Aucun bumper de la bibliothèque n'a de trous de liaison en face des pattes." />
    </template>
    <template #mounting>
      <template v-if="fit">
        <Select :model-value="fit.bumperId" @update:model-value="mountedOn = String($event)">
          <SelectTrigger size="sm" class="bg-card" aria-label="Montée sur"><SelectValue /></SelectTrigger>
          <SelectContent><SelectItem v-for="f in mountable" :key="f.bumperId" :value="f.bumperId">{{ nameOf(f.bumperId) }}</SelectItem></SelectContent>
        </Select>
        <Select :model-value="String(position)" @update:model-value="mount = String($event)">
          <SelectTrigger size="sm" class="bg-card" aria-label="Position de la barre"><SelectValue /></SelectTrigger>
          <SelectContent><SelectItem v-for="(m, i) in fit.mounts" :key="i" :value="String(i)">{{ positionText(m) }}</SelectItem></SelectContent>
        </Select>
      </template>
    </template>
    <template v-if="draft" #form>
      <fieldset :disabled="readonly" class="flex flex-col gap-3">
        <NameFields :part="draft" branded />
        <NumField v-model="draft.geometry.wllKg" label="CMU par point" unit="kg" :step="50" :min="1" :max="100000" tip="Charge maximale d'utilisation de chaque point, comparée à la charge dynamique." />
      </fieldset>
      <FormSection title="Pattes" tip="Elles se goupillent dans les trous de liaison du bumper : les positions possibles s'en déduisent." :disabled="readonly">
        <PairTable v-model="linkPins" v-model:selected="pins" :columns="['x (mm)', 'y (mm)']" fixed :readonly="readonly" />
      </FormSection>
      <FormSection title="Sur les bumpers" tip="C'est le bumper qui choisit sa barre, dans son éditeur.">
        <p v-for="f in fits" :key="f.bumperId" class="flex justify-between gap-2">
          <span class="truncate">{{ nameOf(f.bumperId) }}</span>
          <span class="shrink-0 text-xs" :class="f.used && f.mounts.length === 0 ? 'text-status-alarm' : 'text-muted-foreground'">
            {{ f.used ? "s'en sert, " : "" }}{{ f.mounts.length === 0 ? "ne se goupille pas" : `${f.mounts.length} position${f.mounts.length > 1 ? "s" : ""}` }}
          </span>
        </p>
      </FormSection>
      <FormSection title="Trous de levage" :hint="String(draft.geometry.pickupHoles.length)" tip="Origine au centre de la barre, x le long de la barre, y vers le haut, barre dans son sens normal." :disabled="readonly">
        <PairTable v-model="draft.geometry.pickupHoles" v-model:selected="lifting" :columns="['x (mm)', 'y (mm)']" :min="1" :step="[70, 0]" :readonly="readonly" />
      </FormSection>
      <FormSection title="Masse" :disabled="readonly">
        <template v-if="draft.mass">
          <div class="grid grid-cols-3 gap-2">
            <NumField v-model="draft.mass.massKg" label="Masse" unit="kg" :step="0.1" :min="0" :max="5000" />
            <NumField v-model="draft.mass.cgMm[0]" label="CG x" unit="mm" :step="0.1" :min="-10000" :max="10000" />
            <NumField v-model="draft.mass.cgMm[1]" label="CG y" unit="mm" :step="0.1" :min="-10000" :max="10000" />
          </div>
          <Button v-if="!readonly" size="xs" variant="ghost" class="self-start" @click="draft.mass = null">Retirer</Button>
        </template>
        <template v-else>
          <Button v-if="!readonly" size="xs" variant="outline" class="self-start" @click="draft.mass = { massKg: 0, cgMm: [0, 0] }">+ Masse</Button>
          <p class="text-xs text-status-warn">Sans masse, le poids de la barre manque dans les charges.</p>
        </template>
      </FormSection>
    </template>
  </RiggingShell>
</template>
