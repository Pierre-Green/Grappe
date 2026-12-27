<script setup lang="ts">
// Tout le perçage de l'enceinte, et ce qu'en déduit le calcul.
import { computed } from "vue";
import NumField from "@/components/common/NumField.vue";
import FormSection from "@/components/part-editor/FormSection.vue";
import PairTable from "@/components/part-editor/PairTable.vue";
import { Button } from "@/components/ui/button";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { decimal } from "@/lib/format";
import type { BarHoles, Point3, Vec2 } from "@/lib/types";
import { useSpeakerEditor } from "../context";
import { RIGGING_ROLES } from "../labels";
import HardwareSection from "./HardwareSection.vue";
import SplayTable from "./SplayTable.vue";

const { speaker, readonly, report, view, selection, refitRearBar } = useSpeakerEditor().document;

const HOLES: [keyof BarHoles, string][] = [["latch", "Verrou"], ["anchor", "Ancrage"], ["up660", "Intérieur"], ["up680", "Extérieur"]];
const barHoles = computed({
  get: () => HOLES.map(([k]) => speaker.value!.rearBar.holes[k]),
  set: (list) => HOLES.forEach(([k], i) => (speaker.value!.rearBar.holes[k] = list[i])),
});

const signed = (v: number, digits = 2) => decimal(v, digits).replace("-", "−");
const derived = computed(() => {
  const r = report.value?.report;
  if (!r) return [];
  const at = (p: Vec2) => `${signed(p.x)} ; ${signed(p.y)}`;
  return [
    ["Charnière haute (HT)", at(r.ht), "Trou avant-haut de l'enceinte. Goupille ronde dans trou rond : effort de direction quelconque, moment nul autour de l'axe."],
    ["Charnière basse (HB)", at(r.hb), "Symétrique de HT. C'est la goupille haute de la bielle avant ; sa goupille basse est le HT de l'enceinte du dessous."],
    ["Goupille basse de bielle à 0°", at(r.pv0), "Trou avant-haut de l'enceinte du dessous, dans le repère de celle-ci. Ce n'est pas un pivot fixe : la bielle s'incline de la moitié du splay, ce point décrit un arc."],
    ["Ancrage", at(r.anchorLocal), "Ancrage de la barre arrière, sous la face supérieure."],
    ["Verrou", at(r.latchLocal), "Second point de la barre arrière dans l'enceinte du dessous. Avec l'ancrage, il l'encastre : la barre transmet donc un moment en plus d'une force."],
    ["Coin avant de jonction", at(r.frontEdge), "Arête avant-bas, celle qui porte sur l'enceinte du dessous au splay 0. L'écartement entre caissons se mesure depuis elle."],
    ["Entraxe de bielle", `${signed(r.bielleEntraxe)} mm`, "Longueur de la bielle avant, entre ses deux goupilles. Elle est fixe : c'est son inclinaison qui change d'un cran à l'autre."],
  ];
});
const groups = computed(() =>
  RIGGING_ROLES.map((r) => ({ ...r, points: view.value!.rigging.filter((p) => p.role === r.role) })).filter((g) => g.points.length > 0),
);
/** Les deux flancs ne diffèrent que par y. */
const planar = ([x, , z]: Point3) => `${signed(-x, 1)} ; ${signed(z, 1)}`;
</script>

<template>
  <div v-if="speaker && view" class="flex flex-col gap-4 text-sm">
    <div v-if="report?.problem" role="alert" class="flex flex-col items-start gap-2 rounded-lg border border-status-alarm/50 p-3 text-xs">
      <p><strong class="font-semibold text-status-alarm">Les cotes ne ferment pas :</strong> {{ report.problem }}</p>
      <p>Aucune grappe ne se calcule avec cette enceinte tant que ce n'est pas corrigé.</p>
      <template v-if="!readonly">
        <Button size="xs" variant="outline" @click="refitRearBar">Recaler la barre arrière</Button>
        <p class="text-muted-foreground">Replace les trous de la barre en face de la couronne et de l'ancrage, et ramène le verrou sur leur droite. À reporter sur les pièces.</p>
      </template>
    </div>
    <div v-else-if="report?.report?.barWarnings.length" class="rounded-lg border border-status-warn/50 p-3 text-xs">
      <p class="font-semibold">À revoir sur la barre arrière</p>
      <p v-for="w in report.report.barWarnings" :key="w.what" class="mt-1 tabular-nums">
        {{ w.what }} : {{ signed(w.declaredMm) }} mm, attendu {{ signed(w.expectedMm) }} mm
      </p>
    </div>

    <p v-if="speaker.hinge.x > 0" class="rounded-lg border p-3 text-xs">
      Cette enceinte tourne sur l'arrière : sa charnière et sa bielle sont derrière, sa couronne et sa barre devant.
    </p>
    <FormSection title="Couronne" tip="Les trous qui règlent l'angle avec l'enceinte du dessous." :disabled="readonly">
      <div class="grid grid-cols-3 gap-2">
        <NumField v-model="speaker.crown.radius" label="Rayon" unit="mm" :step="0.1" :min="1" :max="5000" />
        <NumField v-model="speaker.crown.delta" label="Retrait" unit="mm" :step="0.1" :min="0" :max="speaker.crown.radius - 1" tip="Les angles serrés ne tiennent pas sur une seule rangée : la rangée intérieure est en retrait de cette valeur." />
        <NumField v-model="speaker.crown.splay0Angle" label="Angle à 0°" unit="°" :step="0.1" :min="-180" :max="180" />
      </div>
      <SplayTable :speaker="speaker" :holes="report?.report?.holes ?? []" :readonly="readonly" />
    </FormSection>

    <FormSection :title="speaker.hinge.x > 0 ? 'Charnière arrière' : 'Charnière avant'" :disabled="readonly">
      <div class="grid grid-cols-2 gap-2">
        <NumField v-model="speaker.hinge.x" label="x" unit="mm" :step="0.1" :min="-5000" :max="5000" />
        <NumField v-model="speaker.hinge.y" label="y" unit="mm" :step="0.1" :min="-5000" :max="5000" />
        <NumField v-model="speaker.hinge.jointSeparation" label="Séparation à 0°" unit="mm" :step="0.1" :min="1" :max="5000" tip="Distance verticale centre à centre au splay 0 : 2·y + entraxe de bielle." />
        <NumField v-model="speaker.hinge.edgePerp" label="Pince" unit="mm" :step="0.1" :min="0" :max="1000" tip="Recul du trou de charnière depuis la face avant (e⊥, EN 1993-1-8 t.3.9)." />
      </div>
    </FormSection>

    <FormSection title="Ancrage et verrou" tip="Les deux trous où se boulonne la barre arrière de l'enceinte du dessus. Cotés en rayon et angle depuis la charnière haute, comme sur le plan." :disabled="readonly">
      <div class="grid grid-cols-2 gap-2">
        <NumField v-model="speaker.anchor.radius" label="Ancrage, rayon" unit="mm" :step="0.1" :min="1" :max="5000" />
        <NumField v-model="speaker.anchor.angleDeg" label="Ancrage, angle" unit="°" :step="0.1" :min="-360" :max="360" />
        <NumField v-model="speaker.latch.radius" label="Verrou, rayon" unit="mm" :step="0.1" :min="1" :max="5000" />
        <NumField v-model="speaker.latch.angleDeg" label="Verrou, angle" unit="°" :step="0.1" :min="-360" :max="360" />
        <NumField v-model="speaker.latchOffset" label="Entraxe" unit="mm" :step="0.1" :min="1" :max="5000" tip="Bras du couple qui reprend le moment de la barre arrière." />
      </div>
    </FormSection>

    <FormSection title="Barre arrière" tip="Repère barre : distance depuis le petit bout, côté verrou, puis déport vers l'avant." :open="false" :disabled="readonly">
      <PairTable v-model="barHoles" :columns="['Distance (mm)', 'Déport (mm)']" :names="HOLES.map((h) => h[1])" fixed :readonly="readonly" />
      <div class="grid grid-cols-2 gap-2">
        <NumField v-model="speaker.rearBar.length" label="Longueur" unit="mm" :step="0.1" :min="1" :max="5000" />
        <NumField v-model="speaker.rearBar.thickness" label="Épaisseur" unit="mm" :step="0.5" :min="0.5" :max="200" />
        <NumField v-model="speaker.rearBar.holeDiameter" label="Ø des trous" unit="mm" :step="0.01" :min="0.5" :max="200" />
        <NumField v-model="speaker.rearBar.rearEdgeOffset" label="Axe au bord arr." unit="mm" :step="0.5" :min="0" :max="1000" />
        <NumField v-model="speaker.rearBar.massKg" label="Masse" unit="kg" :step="0.01" :min="0" :max="200" />
        <span />
        <NumField v-model="speaker.rearBar.yieldStrength" label="fy" unit="MPa" :step="5" :min="1" :max="3000" />
        <NumField v-model="speaker.rearBar.ultimateStrength" label="fu" unit="MPa" :step="5" :min="1" :max="3000" />
      </div>
      <h3 class="flex items-center text-xs font-medium">
        Largeur le long de la barre<InfoTip text="Interpolée entre deux points. L'élargissement est entièrement vers l'avant." />
      </h3>
      <PairTable v-model="speaker.rearBar.widthProfile" :columns="['Distance (mm)', 'Largeur (mm)']" sorted :min="1" :step="[50, 0]" :readonly="readonly" />
    </FormSection>

    <HardwareSection :speaker="speaker" :readonly="readonly" />

    <FormSection title="Points et valeurs calculés" tip="Mis à jour à chaque changement. Choisis un point pour le voir dans la 3D : il y est dessiné sur la face extérieure des deux flancs." :open="selection.kind === 'rigging'">
      <div>
        <div class="flex justify-between px-2 text-xs text-muted-foreground"><span>Point</span><span>x ; y (mm)</span></div>
        <div v-for="g in groups" :key="g.role" class="mt-1">
          <button
            v-for="p in g.points" :key="p.name" class="flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-xs hover:bg-accent"
            :class="selection.kind === 'rigging' && selection.name === p.name ? 'bg-accent text-accent-foreground' : ''"
            @click="selection = { kind: 'rigging', name: p.name }"
          >
            <span class="size-2 shrink-0 rounded-full" :style="{ background: `var(${g.color})` }" />
            <span class="flex-1 truncate">{{ p.name }}</span>
            <span class="tabular-nums">{{ planar(p.positionsMm[0]) }}</span>
          </button>
        </div>
      </div>
      <dl class="flex flex-col gap-1.5 text-xs tabular-nums">
        <div v-for="[label, value, tip] in derived" :key="label" class="flex justify-between gap-3">
          <dt class="flex items-center text-muted-foreground">{{ label }}<InfoTip :text="tip" /></dt><dd class="text-right">{{ value }}</dd>
        </div>
      </dl>
    </FormSection>
  </div>
</template>
