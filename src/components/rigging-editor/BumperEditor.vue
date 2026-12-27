<script setup lang="ts">
import { computed, ref } from "vue";
import NumField from "@/components/common/NumField.vue";
import OptionalField from "@/components/common/OptionalField.vue";
import AttachmentFields from "@/components/part-editor/AttachmentFields.vue";
import FormSection from "@/components/part-editor/FormSection.vue";
import NameFields from "@/components/part-editor/NameFields.vue";
import PairList from "@/components/part-editor/PairList.vue";
import PairTable from "@/components/part-editor/PairTable.vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { noEquipment } from "@/composables/useCatalog";
import { api } from "@/lib/api";
import { exampleCluster } from "@/lib/exampleCluster";
import { decimal } from "@/lib/format";
import { plain } from "@/lib/objects";
import type { BumperCompatibility, BumperModel, BumperSheet } from "@/lib/types";
import { useBumperBarModelsStore, useBumperModelsStore } from "@/stores/library";
import MountedView from "./MountedView.vue";
import PartPlan, { type HoleGroup, type Picked } from "./PartPlan.vue";
import RiggingShell from "./RiggingShell.vue";
import { useRiggingDocument } from "./useRiggingDocument";

const props = defineProps<{ id: string }>();
const bars = useBumperBarModelsStore();
const document = useRiggingDocument<BumperModel, BumperSheet>("bumpers", useBumperModelsStore(), props.id, api.describeBumper);
const { draft, report, readonly } = document;

const mode = ref<"plan" | "mounted">("plan");
const picked = ref<Picked>(null);
/** La ligne choisie d'une liste, liée au trou choisi sur le plan. */
const row = (key: string) =>
  computed({
    get: () => (picked.value?.key === key ? picked.value.index : null),
    set: (index) => (picked.value = index === null ? null : { key, index }),
  });
const [shackles, links] = [row("shackles"), row("links")];

/** Sur une enceinte qui tourne sur l'arrière, la bielle est derrière et la barre devant. */
const hingeBehind = computed(() => {
  const b = draft.value!;
  return b.pins.frontFromFrontMm + b.pins.rearFromRearMm > b.depth;
});

const plan = computed(() => {
  const b = draft.value!;
  // Tout se cote depuis le milieu de l'enceinte ; les pions, depuis les bords du bumper.
  const offset = b.offsetMm ?? 0;
  const [front, rear, pins] = [offset - b.depth / 2, offset + b.depth / 2, b.pins];
  const groups: HoleGroup[] = [
    { key: "shackles", label: "Manille", color: "--zone-lift", holes: b.rigging.shackleHoles },
    { key: "links", label: "Liaison de barre", color: "--zone-latch", holes: b.rigging.barLinkHoles },
    {
      key: "pins", label: "Pion", color: "--zone-pivot",
      holes: [[front + pins.frontFromFrontMm, pins.heightFromBottomMm], [rear - pins.rearFromRearMm, pins.heightFromBottomMm]],
    },
  ];
  const outline: [number, number][] = [[front, 0], [rear, 0], [rear, b.height], [front, b.height]];
  const cg: [number, number] | null = b.cad ? [b.cad.cgMm[1] - b.cad.yOffsetMm, b.cad.cgMm[2] - b.cad.zOffsetMm] : null;
  return { outline, groups, cg };
});

// --- Montage -----------------------------------------------------------------
const mountedOn = ref<string | null>(null);
const fits = computed(() => report.value?.fits ?? []);
const fit = computed(() => fits.value.find((f) => f.speakerId === mountedOn.value) ?? fits.value.find((f) => f.flown && !f.problem) ?? fits.value[0]);
const bar = computed(() => report.value?.bars.find((b) => b.used));
const barName = (id: string) => bars.items.find((b) => b.id === id)?.name ?? "Barre absente de la bibliothèque";
const withBar = ref(false);
const cluster = computed(() => {
  const f = fit.value;
  if (!f) return null;
  const support = withBar.value && f.flown && bar.value?.mounts.length ? "bar" : "bumper";
  return exampleCluster(f.speakerId, props.id, f.flown ? "flown" : "stacked", support);
});
const equipment = computed(() => ({ ...noEquipment(), bumpers: draft.value ? [plain(draft.value)] : [] }));

// --- Barre de déport ----------------------------------------------------------
const NONE = "none";
const chosenBar = computed({
  get: () => bar.value?.barId ?? draft.value?.bumperBarId ?? NONE,
  set: (id) => {
    if (id === NONE) delete draft.value!.bumperBarId;
    else draft.value!.bumperBarId = id;
  },
});
const mountText = (id: string) => {
  const n = report.value?.bars.find((b) => b.barId === id)?.mounts.length ?? 0;
  return n === 0 ? "ne se goupille pas" : `${n} position${n > 1 ? "s" : ""}`;
};

const rearBars = computed({
  get: () => draft.value!.rearBars.map((b): [number, number] => [b.topHoleAlongMm, b.topHoleLateralMm]),
  set: (list) => list.forEach(([along, lateral], i) => Object.assign(draft.value!.rearBars[i], { topHoleAlongMm: along, topHoleLateralMm: lateral })),
});
function addRearBar() {
  const list = draft.value!.rearBars;
  const model = list[list.length - 1] ?? { topHoleAlongMm: 200, topHoleLateralMm: 0, tiltDeg: -10 };
  list.push({ ...model, tiltDeg: list.length ? Math.max(...list.map((b) => b.tiltDeg)) + 10 : 0 });
}
const make = (speakerModelId: string): BumperCompatibility => ({ speakerModelId, flown: true, stacked: true });
const addCad = () =>
  (draft.value!.cad = { massKg: 0, cgMm: [0, 0, 0], yOffsetMm: 0, zOffsetMm: 0, pinFlankXMm: null, verified: false });
</script>

<template>
  <RiggingShell v-model:mode="mode" :document="document">
    <template #view>
      <PartPlan v-if="mode === 'plan'" v-model:picked="picked" :outline="plan.outline" :groups="plan.groups" :centre-of-gravity="plan.cg" label="Plan du bumper, de profil" />
      <MountedView v-else :cluster="cluster" :equipment="equipment" empty="Aucune enceinte de la bibliothèque ne se monte avec ce bumper." />
    </template>
    <template #mounting>
      <Select v-if="fit" :model-value="fit.speakerId" @update:model-value="mountedOn = String($event)">
        <SelectTrigger size="sm" class="bg-card" aria-label="Montée sur"><SelectValue /></SelectTrigger>
        <SelectContent><SelectItem v-for="f in fits" :key="f.speakerId" :value="f.speakerId">{{ f.speakerName }}</SelectItem></SelectContent>
      </Select>
      <label v-if="fit?.flown && bar?.mounts.length" class="flex items-center gap-2 rounded-md bg-card px-2 py-1 text-xs"><Checkbox v-model="withBar" />Avec la barre de déport</label>
    </template>
    <template v-if="draft" #form>
      <fieldset :disabled="readonly" class="flex flex-col gap-3"><NameFields :part="draft" tagged branded /></fieldset>

      <FormSection title="Cotes" :disabled="readonly">
        <div class="grid grid-cols-2 gap-2">
          <NumField v-model="draft.depth" label="Profondeur" unit="mm" :step="1" :min="50" :max="10000" tip="Étendue avant-arrière du bumper." />
          <NumField v-model="draft.height" label="Hauteur" unit="mm" :step="1" :min="10" :max="2000" />
          <OptionalField :model-value="draft.width" label="Largeur" unit="mm" empty="Celle de l'enceinte" :step="1" :min="10" :max="10000" @update:model-value="draft.width = $event ?? undefined" />
          <NumField :model-value="draft.offsetMm ?? 0" label="Recul" unit="mm" :step="1" :min="-10000" :max="10000" tip="De combien le milieu du bumper est derrière celui de l'enceinte. Négatif : devant." @update:model-value="draft.offsetMm = $event" />
          <OptionalField :model-value="draft.rigging.wllKg" label="CMU par point" unit="kg" empty="Inconnue" :step="50" :min="1" :max="100000" tip="Charge maximale d'utilisation de chaque point, comparée à la charge dynamique. Sans elle, la charge s'affiche mais n'est pas vérifiée." @update:model-value="draft.rigging.wllKg = $event ?? undefined" />
          <NumField :model-value="draft.speakerGapMm ?? 0" label="Jour dessous" unit="mm" :step="0.1" :min="0" :max="500" tip="Entre le dessous du bumper et le dessus de l'enceinte du haut." @update:model-value="draft.speakerGapMm = $event" />
        </div>
      </FormSection>

      <FormSection title="Liaison avec l'enceinte" tip="En vol, la bielle avant et la barre arrière placent le bumper. Elles doivent arriver en face des deux pions." :disabled="readonly">
        <div class="grid grid-cols-2 gap-2">
          <NumField v-model="draft.pins.frontFromFrontMm" :label="hingeBehind ? 'Pion de bielle, depuis l\'avant' : 'Pion avant, recul'" unit="mm" :step="0.1" :min="0" :max="draft.depth" tip="Depuis la face avant du bumper, comme sur le plan." />
          <NumField v-model="draft.pins.rearFromRearMm" :label="hingeBehind ? 'Pion de barre, depuis l\'arrière' : 'Pion arrière, recul'" unit="mm" :step="0.1" :min="0" :max="draft.depth" tip="Depuis la face arrière du bumper." />
          <NumField v-model="draft.pins.heightFromBottomMm" label="Hauteur des pions" unit="mm" :step="0.1" :min="0" :max="draft.height" />
          <NumField v-model="draft.pivotBarUsableLengthMm" :label="hingeBehind ? 'Bielle' : 'Bielle avant'" unit="mm" :step="0.1" :min="1" :max="2000" tip="Entraxe entre la charnière haute du caisson et la goupille haute dans le bumper." />
        </div>
        <h3 class="text-xs font-medium">Barres arrière</h3>
        <PairTable v-if="draft.rearBars.length > 0" v-model="rearBars" :columns="['Distance (mm)', 'Déport (mm)']" :names="draft.rearBars.map((b) => `${b.tiltDeg}°`)" fixed :readonly="readonly" />
        <div v-for="(b, i) in draft.rearBars.filter(() => draft!.rearBars.length > 1)" :key="i" class="flex items-end gap-2">
          <NumField v-model="b.tiltDeg" :label="`Inclinaison de la barre ${i + 1}`" unit="°" :step="1" :min="-90" :max="90" class="flex-1" />
          <Button v-if="!readonly" size="sm" variant="ghost" @click="draft.rearBars.splice(i, 1)">Retirer</Button>
        </div>
        <p class="text-xs text-muted-foreground">Trou haut mesuré depuis l'ancrage, le long de l'axe de la barre, déport vers l'avant. Une barre par inclinaison ; le vol monte celle à 0°.</p>
        <Button v-if="!readonly" size="xs" variant="outline" class="self-start" @click="addRearBar">+ Barre arrière</Button>
      </FormSection>

      <FormSection title="Trous de manille" :hint="String(draft.rigging.shackleHoles.length)" tip="Origine sous le bumper, au milieu de l'enceinte, x vers l'arrière, y vers le haut. Ce sont les seuls points où le calcul peut accrocher en vol." :disabled="readonly">
        <PairTable v-model="draft.rigging.shackleHoles" v-model:selected="shackles" :columns="['x (mm)', 'y (mm)']" :first="[0, draft.height]" :step="[50, 0]" :readonly="readonly" />
      </FormSection>
      <FormSection title="Barre de déport" tip="C'est le bumper qui choisit sa barre. Elle se goupille dans ses trous de liaison." :disabled="readonly">
        <Select v-model="chosenBar" :disabled="readonly">
          <SelectTrigger class="w-full" aria-label="Barre de déport"><SelectValue>{{ chosenBar === NONE ? "Sans barre" : barName(chosenBar) }}</SelectValue></SelectTrigger>
          <SelectContent>
            <SelectItem :value="NONE">Sans barre</SelectItem>
            <SelectItem v-for="b in bars.items" :key="b.id" :value="b.id">{{ b.name }}, {{ mountText(b.id) }}</SelectItem>
            <SelectItem v-if="chosenBar !== NONE && !bars.items.some((b) => b.id === chosenBar)" :value="chosenBar">{{ barName(chosenBar) }}</SelectItem>
          </SelectContent>
        </Select>
        <p v-if="bar" class="text-xs" :class="bar.mounts.length === 0 ? 'text-status-alarm' : 'text-muted-foreground'">
          {{ bar.mounts.length === 0 ? "Elle ne se goupille pas : aucune paire de trous de liaison n'est en face de ses pattes." : `Elle se monte dans ${mountText(bar.barId)}.` }}
        </p>
        <h3 class="text-xs font-medium">Trous de liaison</h3>
        <PairTable v-model="draft.rigging.barLinkHoles" v-model:selected="links" :columns="['x (mm)', 'y (mm)']" :first="[0, draft.height / 2]" :step="[30, 0]" :readonly="readonly" />
      </FormSection>

      <FormSection title="Attaches" tip="Le nom du système d'accroche en haut et en bas. Le bumper se monte avec toutes les enceintes qui portent le même nom en face." :disabled="readonly">
        <AttachmentFields :part="draft" />
      </FormSection>
      <FormSection title="Cas particuliers" tip="Passe avant les attaches, pour une enceinte précise." :open="draft.compatibleSpeakers.length > 0 && !draft.attachments" :disabled="readonly">
        <PairList :list="draft.compatibleSpeakers" :readonly="readonly" :make="make" />
      </FormSection>
      <FormSection title="Ce qui se monte" tip="Dans ta bibliothèque. L'écart est celui qui reste en vol entre les pièces et les pions ; au-delà de 2 mm, rien ne se calcule.">
        <div v-for="f in fits" :key="f.speakerId">
          <p class="flex justify-between gap-2"><span class="truncate">{{ f.speakerName }}</span><span class="shrink-0 text-xs text-muted-foreground tabular-nums">{{ [f.flown && "vol", f.stacked && "stack"].filter(Boolean).join(" et ") }}<template v-if="f.gapMm !== null && !f.problem">, écart {{ decimal(f.gapMm, 2) }} mm</template></span></p>
          <p v-if="f.problem" class="text-xs text-status-alarm">{{ f.problem }}</p>
        </div>
        <p v-if="fits.length === 0" class="text-xs text-muted-foreground">Aucune enceinte.</p>
      </FormSection>

      <FormSection title="Masse et repère CAO" tip="Sert au poids du bumper et à l'export Ansys. Repère CAO : y = x + décalage y, z = y + décalage z." :open="false" :disabled="readonly">
        <template v-if="draft.cad">
          <div class="grid grid-cols-3 gap-2">
            <NumField v-model="draft.cad.massKg" label="Masse" unit="kg" :step="0.1" :min="0" :max="5000" />
            <NumField v-model="draft.cad.yOffsetMm" label="Décalage y" unit="mm" :step="1" :min="-10000" :max="10000" />
            <NumField v-model="draft.cad.zOffsetMm" label="Décalage z" unit="mm" :step="1" :min="-10000" :max="10000" />
            <NumField v-for="(axis, i) in ['CG x', 'CG y', 'CG z']" :key="axis" v-model="draft.cad.cgMm[i]" :label="axis" unit="mm" :step="0.1" :min="-10000" :max="10000" />
          </div>
          <OptionalField v-model="draft.cad.pinFlankXMm" label="Flanc des pions, x" unit="mm" empty="Non donné" :min="-10000" :max="10000" />
          <label class="flex items-center gap-2 text-xs"><Checkbox v-model="draft.cad.verified" />Repère vérifié sur le modèle CAO</label>
          <Button v-if="!readonly" size="xs" variant="ghost" class="self-start" @click="draft.cad = null">Retirer</Button>
        </template>
        <Button v-else-if="!readonly" size="xs" variant="outline" class="self-start" @click="addCad">+ Masse et repère</Button>
        <p v-if="!draft.cad" class="text-xs text-status-warn">Sans masse, le poids du bumper manque dans les charges.</p>
      </FormSection>
    </template>
  </RiggingShell>
</template>
