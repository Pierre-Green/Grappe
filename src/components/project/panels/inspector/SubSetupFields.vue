<script setup lang="ts">
// Montage de subs : quelques cotes, et le calcul rend le réglage de chaque caisse.
import { computed } from "vue";
import NumField from "@/components/common/NumField.vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { decimal } from "@/lib/format";
import type { CabinetView, SubModule, SubRowShape, SubSetup } from "@/lib/types";

const MODULES: { value: SubModule; label: string }[] = [
  { value: "single", label: "Sub seul" },
  { value: "endfire", label: "Endfire" },
  { value: "gradient", label: "Gradient" },
  { value: "flipped", label: "Retourné" },
];
const SHAPES: { value: SubRowShape; label: string }[] = [
  { value: "line", label: "Ligne" },
  { value: "arc", label: "Arc physique" },
  { value: "virtualArc", label: "Arc virtuel" },
];
const QUARTER_WAVE = "Le quart de la longueur d'onde à favoriser : 1,4 m pour 63 Hz, 1,7 m pour 50 Hz.";

const setup = defineModel<SubSetup | null>({ required: true });
/** `widthM` : largeur d'une caisse, pour l'écartement de départ. */
const props = defineProps<{ view?: CabinetView; widthM: number }>();

const shown = computed<SubSetup>(() => setup.value ?? {
  module: "single", depthCount: 3, depthSpacingM: 1.4, balanced: true,
  shape: "line", count: 1, spacingM: Math.ceil(props.widthM * 10 + 1) / 10, angleDeg: 60,
});
const change = (part: Partial<SubSetup>) => (setup.value = { ...shown.value, ...part });
const deep = computed(() => shown.value.module === "endfire" || shown.value.module === "gradient");
const stacked = computed(() => shown.value.module === "endfire" || shown.value.module === "flipped");
</script>

<template>
  <div role="group" aria-label="Montage de subs" class="flex flex-col gap-2">
    <div class="flex items-center justify-between">
      <span class="flex items-center text-xs text-muted-foreground">
        Montage de subs
        <InfoTip text="Un module directif, répété en rangée. Endfire : l'une derrière l'autre. Gradient : deux caisses, celle de derrière inversée. Retourné : une pile cardioïde, dont une caisse sur trois regarde derrière. La position est celle de la caisse avant, au milieu de la rangée : le reste est à côté ou derrière. Le gain, le retard et la polarité de la source s'ajoutent à ceux de chaque caisse." />
      </span>
      <Button v-if="setup" size="xs" variant="ghost" @click="setup = null">Un seul sub</Button>
    </div>
    <div class="grid grid-cols-2 gap-2">
      <div class="flex min-w-0 flex-col gap-1">
        <Label class="text-xs text-muted-foreground">Module</Label>
        <Select :model-value="shown.module" @update:model-value="change({ module: $event as SubModule })">
          <SelectTrigger class="w-full" aria-label="Module"><SelectValue /></SelectTrigger>
          <SelectContent><SelectItem v-for="m in MODULES" :key="m.value" :value="m.value">{{ m.label }}</SelectItem></SelectContent>
        </Select>
      </div>
      <div class="flex min-w-0 flex-col gap-1">
        <Label class="text-xs text-muted-foreground">Rangée</Label>
        <Select :model-value="shown.shape" @update:model-value="change({ shape: $event as SubRowShape })">
          <SelectTrigger class="w-full" aria-label="Rangée"><SelectValue /></SelectTrigger>
          <SelectContent><SelectItem v-for="s in SHAPES" :key="s.value" :value="s.value">{{ s.label }}</SelectItem></SelectContent>
        </Select>
      </div>
      <NumField
        v-if="stacked" :model-value="shown.depthCount" label="Caisses par module" :step="1" :min="2" :max="8"
        :tip="shown.module === 'flipped' ? 'Empilées. Environ une sur trois est retournée.' : undefined"
        @update:model-value="change({ depthCount: Math.round($event) })"
      />
      <NumField
        v-if="deep" :model-value="shown.depthSpacingM" label="Écart en profondeur" unit="m" :step="0.1" :min="0.1" :max="20" :tip="QUARTER_WAVE"
        @update:model-value="change({ depthSpacingM: $event })"
      />
      <NumField :model-value="shown.count" label="Modules en rangée" :step="1" :min="1" :max="64" @update:model-value="change({ count: Math.round($event) })" />
      <template v-if="shown.count > 1">
        <NumField
          :model-value="shown.spacingM" label="Écart entre modules" unit="m" :step="0.1" :min="0.1" :max="20"
          tip="De centre à centre. Au-delà d'une demi-longueur d'onde (1,7 m à 100 Hz), des lobes apparaissent sur les côtés."
          @update:model-value="change({ spacingM: $event })"
        />
        <NumField v-if="shown.shape !== 'line'" :model-value="shown.angleDeg" label="Ouverture de l'arc" unit="°" :step="5" :min="0" :max="180" @update:model-value="change({ angleDeg: $event })" />
      </template>
    </div>
    <label v-if="shown.module === 'flipped'" class="flex items-center gap-2 text-xs">
      <Checkbox :model-value="shown.balanced" @update:model-value="change({ balanced: $event === true })" />
      Baisser les caisses de face
      <InfoTip text="Face et arrière jouent alors au même niveau, et l'arrière s'annule dans ce calcul, qui suppose des caisses omnidirectionnelles. Une vraie caisse rayonne déjà moins derrière elle : décoche pour garder le même gain partout." />
    </label>
    <p v-if="view?.warning" class="text-xs text-status-warn">{{ view.warning }}</p>
    <div v-if="view && view.drives.length > 1" class="max-h-56 overflow-y-auto">
      <table class="w-full text-right text-xs tabular-nums">
        <caption class="pb-1 text-left text-muted-foreground">Réglage de chaque caisse (m) : de gauche à droite, puis {{ setup?.module === "flipped" ? "du sol vers le haut" : "de l'avant vers l'arrière" }}</caption>
        <thead class="text-muted-foreground">
          <tr><th class="text-left font-normal">Avant · gauche</th><th class="font-normal">Retard</th><th class="font-normal">Gain</th><th class="font-normal">Pol.</th></tr>
        </thead>
        <tbody>
          <tr v-for="(d, i) in view.drives" :key="i">
            <td class="text-left">{{ decimal(view.boxes[i].center[0]) }} · {{ decimal(view.boxes[i].center[1]) }}<span v-if="d.reversed" class="text-muted-foreground"> retournée</span></td>
            <td>{{ decimal(d.delayMs, 2) }} ms</td>
            <td>{{ decimal(d.gainDb) }} dB</td>
            <td>{{ d.inverted ? "−" : "+" }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </div>
</template>
