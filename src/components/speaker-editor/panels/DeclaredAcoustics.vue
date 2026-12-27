<script setup lang="ts">
// Ce que la fiche dit du rayonnement. La prédiction s'en sert là où aucune mesure ne
// la remplace.
import { computed } from "vue";
import NumField from "@/components/common/NumField.vue";
import OptionalField from "@/components/common/OptionalField.vue";
import FormSection from "@/components/part-editor/FormSection.vue";
import PairTable from "@/components/part-editor/PairTable.vue";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { setSpeakerKind, speakerKind, type SourceKind } from "@/lib/sources";
import { useSpeakerEditor } from "../context";
import CabinetAcoustics from "./CabinetAcoustics.vue";

const { speaker, cabinet, readonly } = useSpeakerEditor().document;
const acoustics = computed(() => speaker.value!.acoustics);
const KINDS: { value: SourceKind; label: string }[] = [
  { value: "lineSource", label: "Line source, front plan" },
  { value: "cca", label: "CCA, front courbe" },
  { value: "pointSource", label: "Point source" },
  { value: "subwoofer", label: "Sub" },
];
const kind = computed({
  get: () => speakerKind(speaker.value!),
  set: (k) => setSpeakerKind(speaker.value!, k),
});
const guide = computed(() => acoustics.value.guideMeasurement);
</script>

<template>
  <CabinetAcoustics v-if="cabinet" :cabinet="cabinet" :readonly="readonly" />
  <div v-else-if="speaker" class="flex flex-col gap-4 text-sm">
    <fieldset :disabled="readonly" class="flex flex-col gap-3">
      <div class="flex flex-col gap-1">
        <Label class="text-xs text-muted-foreground">Type</Label>
        <Select v-model="kind" :disabled="readonly">
          <SelectTrigger class="w-full"><SelectValue /></SelectTrigger>
          <SelectContent><SelectItem v-for="k in KINDS" :key="k.value" :value="k.value">{{ k.label }}</SelectItem></SelectContent>
        </Select>
      </div>
      <div class="grid grid-cols-2 gap-2">
        <NumField v-model="acoustics.fs" label="Fs" unit="Hz" :step="1" :min="1" :max="2000" :tip="acoustics.direct ? undefined : 'Limite basse : la prédiction y coupe le grave, −6 dB puis 24 dB par octave.'" />
        <NumField v-if="kind !== 'subwoofer'" v-model="acoustics.directivityHorizontal" label="Horizontal" unit="°" :step="5" :min="0" :max="360" />
        <NumField
          v-if="kind === 'cca' || kind === 'pointSource'" v-model="acoustics.directivityVertical" label="Vertical" unit="°" :step="1" :min="0" :max="360"
          tip="Ouverture d'une caisse seule. Pour un front courbe, c'est aussi le splay maximal exploitable."
        />
        <template v-if="acoustics.direct">
          <NumField v-model="acoustics.direct.bandHz[0]" label="De" unit="Hz" :step="5" :min="10" :max="acoustics.direct.bandHz[1] - 1" />
          <NumField v-model="acoustics.direct.bandHz[1]" label="À" unit="Hz" :step="5" :min="acoustics.direct.bandHz[0] + 1" :max="24000" />
        </template>
      </div>
    </fieldset>

    <template v-if="!acoustics.direct">
      <FormSection title="Guide" :disabled="readonly">
        <div class="grid grid-cols-2 gap-2">
          <NumField v-model="acoustics.wgOutputHeight" label="Hauteur de bouche" unit="mm" :step="1" :min="0" :max="5000" tip="Le D des critères WST. 0 : non renseignée." />
          <NumField v-model="acoustics.wgLevelAtHalfCoverageDb" label="Niveau à mi-secteur" unit="dB" :step="0.5" :min="-60" :max="0" tip="−6 dB donne un raccord plat entre deux caisses voisines." />
          <NumField
            v-if="kind === 'lineSource'" v-model="acoustics.wgIsophaseSectorDeg" label="Secteur isophase" unit="°" :step="0.1" :min="0" :max="90"
            tip="Ouverture encore rayonnée par un front supposé plan. 0 : parfaitement plan."
          />
          <OptionalField v-model="acoustics.omniBelowHz" label="Raccord du grave" unit="Hz" empty="Aucun" :min="20" :max="5000" tip="En dessous, la prédiction suppose un grave omnidirectionnel, sauf si un relevé de la voie Grave le donne." />
        </div>
      </FormSection>
      <FormSection title="Front relevé" tip="Ajusté sur des polaires simulées ou mesurées. Il remplace la hauteur de bouche et le front théorique." :disabled="readonly">
        <template v-if="guide">
          <div class="grid grid-cols-2 gap-2">
            <NumField v-model="guide.acousticMouthHeightMm" label="Bouche acoustique" unit="mm" :step="1" :min="1" :max="5000" />
            <OptionalField v-model="guide.wavefrontRadiusM" label="Rayon du front" unit="m" empty="Plan" :step="0.1" :min="0.01" :max="1000" />
          </div>
          <h3 class="text-xs font-medium">Niveau au bord du secteur</h3>
          <PairTable v-model="guide.edgeLevelDb" :columns="['Hz', 'dB']" sorted :first="[1000, -6]" :step="[1000, 0]" :readonly="readonly" />
          <Button v-if="!readonly" size="xs" variant="ghost" class="self-start" @click="acoustics.guideMeasurement = null">Retirer ce relevé</Button>
        </template>
        <Button
          v-else-if="!readonly" size="xs" variant="outline" class="self-start"
          @click="acoustics.guideMeasurement = { acousticMouthHeightMm: acoustics.wgOutputHeight || 400, wavefrontRadiusM: null, edgeLevelDb: [] }"
        >
          + Relevé du front
        </Button>
        <p v-else class="text-xs text-muted-foreground">Aucun.</p>
      </FormSection>
    </template>
  </div>
</template>
