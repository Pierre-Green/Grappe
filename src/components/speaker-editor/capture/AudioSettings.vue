<script setup lang="ts">
// La carte son, son câblage, et ce qu'elle joue.
import { computed } from "vue";
import NumField from "@/components/common/NumField.vue";
import { Button } from "@/components/ui/button";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { decimal } from "@/lib/format";
import { useSpeakerEditor } from "../context";
import { SIMULATED } from "./useCapture";

const { capture } = useSpeakerEditor();
const { settings, devices, input, output, simulated, calibration, calibrating, started, running } = capture;
const inputs = computed(() => devices.value.filter((d) => d.inputs > 0));
const outputs = computed(() => devices.value.filter((d) => d.outputs > 0));
const channels = (n: number | undefined) => Array.from({ length: n ?? 0 }, (_, i) => i);
const NONE = "none";
</script>

<template>
  <fieldset class="flex flex-col gap-3" :disabled="running">
    <div class="flex flex-col gap-1">
      <Label class="text-xs text-muted-foreground">Entrée</Label>
      <Select v-model="settings.inputId" :disabled="started">
        <SelectTrigger class="w-full" aria-label="Carte son en entrée"><SelectValue placeholder="Choisir" /></SelectTrigger>
        <SelectContent>
          <SelectItem v-for="d in inputs" :key="d.id" :value="d.id">{{ d.name }}</SelectItem>
          <SelectItem :value="SIMULATED">Enceinte simulée, pour essayer</SelectItem>
        </SelectContent>
      </Select>
    </div>
    <template v-if="!simulated">
      <div class="grid grid-cols-2 gap-2">
        <div class="flex min-w-0 flex-col gap-1">
          <Label class="text-xs text-muted-foreground">Voie du micro</Label>
          <Select :model-value="String(settings.micChannel)" @update:model-value="settings.micChannel = Number($event)">
            <SelectTrigger class="w-full" aria-label="Voie du micro"><SelectValue /></SelectTrigger>
            <SelectContent><SelectItem v-for="c in channels(input?.inputs)" :key="c" :value="String(c)">Entrée {{ c + 1 }}</SelectItem></SelectContent>
          </Select>
        </div>
        <div class="flex min-w-0 flex-col gap-1">
          <Label class="flex items-center text-xs text-muted-foreground">
            Retour de référence
            <InfoTip text="Un câble qui ramène la sortie de la carte sur une entrée. Il donne le retard exact du son : sans lui, pas de phase ni de distance vérifiée." />
          </Label>
          <Select
            :model-value="settings.referenceChannel === null ? NONE : String(settings.referenceChannel)"
            @update:model-value="settings.referenceChannel = $event === NONE ? null : Number($event)"
          >
            <SelectTrigger class="w-full" aria-label="Retour de référence"><SelectValue /></SelectTrigger>
            <SelectContent>
              <SelectItem :value="NONE">Aucun</SelectItem>
              <SelectItem v-for="c in channels(input?.inputs)" :key="c" :value="String(c)" :disabled="c === settings.micChannel">Entrée {{ c + 1 }}</SelectItem>
            </SelectContent>
          </Select>
        </div>
      </div>
      <div class="grid grid-cols-2 gap-2">
        <div class="flex min-w-0 flex-col gap-1">
          <Label class="text-xs text-muted-foreground">Sortie</Label>
          <Select v-model="settings.outputId">
            <SelectTrigger class="w-full" aria-label="Carte son en sortie"><SelectValue placeholder="Choisir" /></SelectTrigger>
            <SelectContent><SelectItem v-for="d in outputs" :key="d.id" :value="d.id">{{ d.name }}</SelectItem></SelectContent>
          </Select>
        </div>
        <div class="flex min-w-0 flex-col gap-1">
          <Label class="text-xs text-muted-foreground">Voie de l'enceinte</Label>
          <Select :model-value="String(settings.outputChannel)" @update:model-value="settings.outputChannel = Number($event)">
            <SelectTrigger class="w-full" aria-label="Voie de l'enceinte"><SelectValue /></SelectTrigger>
            <SelectContent><SelectItem v-for="c in channels(output?.outputs)" :key="c" :value="String(c)">Sortie {{ c + 1 }}</SelectItem></SelectContent>
          </Select>
        </div>
      </div>
      <div class="flex items-center justify-between gap-2 text-xs">
        <span class="text-muted-foreground">
          {{ calibration === null ? "Micro pas étalonné : niveaux relatifs." : `Étalonné : ${decimal(calibration)} dB SPL à pleine échelle.` }}
        </span>
        <Button size="xs" variant="outline" :disabled="calibrating || !input" title="Pose un calibreur de 94 dB sur le micro, allume-le, puis clique" @click="capture.calibrate">
          {{ calibrating ? "Écoute…" : "Étalonner à 94 dB" }}
        </Button>
      </div>
    </template>
    <div class="grid grid-cols-2 gap-2">
      <NumField v-model="settings.sweep.levelDbfs" label="Niveau du sweep" unit="dBFS" :step="1" :min="-90" :max="0" />
      <NumField v-model="settings.sweep.durationS" label="Durée" unit="s" :step="0.5" :min="0.1" :max="30" />
    </div>
    <fieldset class="grid grid-cols-3 gap-2" :disabled="started">
      <NumField v-model="settings.sweep.fromHz" label="De" unit="Hz" :step="10" :min="5" :max="10000" />
      <NumField v-model="settings.sweep.toHz" label="À" unit="Hz" :step="1000" :min="20" :max="46000" />
      <div v-if="!simulated" class="flex min-w-0 flex-col gap-1">
        <Label class="text-xs text-muted-foreground">Échantillonnage</Label>
        <Select :model-value="String(settings.sampleRateHz)" :disabled="started" @update:model-value="settings.sampleRateHz = Number($event)">
          <SelectTrigger class="w-full" aria-label="Fréquence d'échantillonnage"><SelectValue /></SelectTrigger>
          <SelectContent><SelectItem v-for="r in input?.sampleRatesHz" :key="r" :value="String(r)">{{ decimal(r / 1000) }} kHz</SelectItem></SelectContent>
        </Select>
      </div>
    </fieldset>
  </fieldset>
</template>
