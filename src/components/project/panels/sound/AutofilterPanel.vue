<script setup lang="ts">
// Autofilter : ses réglages et son bilan pour tout le projet. Les filtres d'une
// source sont dans ses propres réglages.
import { computed, ref, watch } from "vue";
import { api } from "@/lib/api";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import NumField from "@/components/common/NumField.vue";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { decimal, formatDb, formatHz } from "@/lib/format";
import { useProjectContext } from "../../context";
import CapStatus from "./CapStatus.vue";

const { project, prediction, layout } = useProjectContext();
const { scene, selection } = project;
const { autofilter, autofilterError } = prediction;

const sources = computed(() => {
  const filtered = autofilter.value?.filters.arrays.map((a) => a.arrayId) ?? [];
  const named = (kind: "array" | "cabinet", list: { id: string; name: string }[] = []) =>
    list.filter((s) => filtered.includes(s.id)).map((s) => ({ kind, id: s.id, name: s.name }));
  return [...named("array", scene.value?.arrays), ...named("cabinet", scene.value?.cabinets)];
});
function openFilters({ kind, id }: { kind: "array" | "cabinet"; id: string }) {
  layout.openSettings("filters");
  selection.value = { kind, id };
}
const exported = ref<{ text: string; failed: boolean } | null>(null);
watch(autofilter, () => (exported.value = null));
const RATES_HZ = [44100, 48000, 88200, 96000, 192000];
/** Retard des FIR, ms : le même pour tous. */
const delayMs = computed(() => {
  const { taps, sampleRateHz } = scene.value!.autofilter;
  return (Math.floor((taps - 1) / 2) / sampleRateHz) * 1000;
});
/** Un FIR ne distingue rien de plus fin que deux fois fs / taps : il faut que Fmin soit au-dessus. */
const neededTaps = computed(() => {
  const { taps, sampleRateHz, firMinHz } = scene.value!.autofilter;
  const needed = Math.ceil((2 * sampleRateHz) / firMinHz);
  return taps < needed ? needed : null;
});
async function exportFirs() {
  if (!scene.value || !autofilter.value) return;
  try {
    const path = await api.exportFilters({ ...scene.value, equipment: project.equipment.value }, autofilter.value.filters);
    exported.value = path ? { text: `Écrit dans ${path}`, failed: false } : null;
  } catch (e) {
    exported.value = { text: String(e), failed: true };
  }
}
</script>

<template>
  <section v-if="scene" class="flex flex-col gap-2">
    <label class="flex items-center gap-2 text-sm font-semibold">
      <Checkbox v-model="scene.autofilter.enabled" />
      Autofilter
      <InfoTip text="Un FIR à phase linéaire par boîte, qui atténue seulement : il égalise le niveau dans le public et tient les plafonds. Il règle les line sources et les CCA des grappes, et les enceintes posées seules, sauf les subs. Une enceinte seule n'a qu'un filtre : il l'équilibre avec les autres et porte le timbre de la target, sans changer sa couverture. Coche ou décoche pour comparer avant et après sur la carte." />
    </label>
    <template v-if="scene.autofilter.enabled">
      <div class="grid grid-cols-2 gap-2">
        <NumField
          v-model="scene.autofilter.firMinHz" label="Fmin des FIR" unit="Hz" :step="50" :min="100" :max="2000"
          tip="Les FIR restent à plat en dessous, puis agissent peu à peu sur une octave. Si tu les charges sur la voie médium/aigu, reste au-dessus du raccord de l'enceinte."
        />
        <div class="flex min-w-0 flex-col justify-end gap-1">
          <Label class="text-xs text-muted-foreground">Échantillonnage</Label>
          <Select :model-value="String(scene.autofilter.sampleRateHz)" @update:model-value="scene.autofilter.sampleRateHz = Number($event)">
            <SelectTrigger class="w-full" aria-label="Fréquence d'échantillonnage"><SelectValue /></SelectTrigger>
            <SelectContent><SelectItem v-for="r in RATES_HZ" :key="r" :value="String(r)">{{ decimal(r / 1000, r % 1000 ? 1 : 0) }} kHz</SelectItem></SelectContent>
          </Select>
        </div>
        <NumField
          :model-value="scene.autofilter.taps" label="Taps" :step="128" :min="32" :max="8192"
          tip="Nombre de coefficients par FIR, selon ce que ton processeur accepte. Plus il y en a, plus le FIR est précis dans le grave, et plus il retarde."
          @update:model-value="scene.autofilter.taps = Math.round($event)"
        />
        <NumField v-model="scene.autofilter.maxAttenuationDb" label="Atténuation max" unit="dB" :step="1" :min="0" :max="24" />
        <NumField
          :model-value="scene.autofilter.boxesPerChannel" label="Boîtes par canal" :step="1" :min="1" :max="4"
          @update:model-value="scene.autofilter.boxesPerChannel = Math.round($event)"
        />
      </div>
      <p class="text-xs text-muted-foreground tabular-nums">Retard des FIR : {{ decimal(delayMs, 2) }} ms.</p>
      <p v-if="neededTaps" class="text-xs text-status-warn">
        Trop court pour agir proprement dès {{ formatHz(scene.autofilter.firMinHz) }} : il faut environ {{ neededTaps }} taps, ou une Fmin plus haute.
      </p>
      <p v-if="autofilterError" role="alert" class="text-xs wrap-anywhere text-destructive">{{ autofilterError }}</p>

      <template v-if="autofilter">
        <dl class="grid grid-cols-[1fr_auto] gap-x-2 gap-y-1 text-xs tabular-nums">
          <template v-if="autofilter.target">
            <dt class="text-muted-foreground">Écart à la target</dt>
            <dd>{{ decimal(autofilter.target.errorBeforeDb) }} → {{ decimal(autofilter.target.errorAfterDb) }} dB</dd>
            <dt class="text-muted-foreground">Reste devant / au fond</dt>
            <dd>{{ formatDb(autofilter.target.nearErrorDb) }} / {{ formatDb(autofilter.target.farErrorDb) }}</dd>
          </template>
          <template v-else>
            <dt class="text-muted-foreground">Écart type dans le public</dt>
            <dd>{{ decimal(autofilter.stdBeforeDb) }} → {{ decimal(autofilter.stdAfterDb) }} dB</dd>
          </template>
          <dt class="text-muted-foreground">Niveau moyen du public</dt>
          <dd>{{ formatDb(autofilter.levelChangeDb) }}</dd>
        </dl>
        <p class="text-xs text-muted-foreground">
          Action progressive dès {{ formatHz(autofilter.startHz) }}, complète à {{ formatHz(autofilter.fullHz) }}. Bilan au-dessus.
        </p>
        <p v-if="autofilter.target && autofilter.target.nearErrorDb < -2" class="text-xs text-status-warn">
          Il manque du niveau devant, et un filtre ne peut pas en ajouter : oriente davantage une enceinte ou le bas
          d'une grappe vers les premiers rangs, ou ajoute une point source en front-fill.
        </p>
        <p v-if="autofilter.target && autofilter.target.farErrorDb < -2" class="text-xs text-status-warn">
          Il manque du niveau au fond, et un filtre ne peut pas en ajouter : relève une enceinte ou le haut d'une grappe,
          resserre ses angles, ou ajoute un rappel.
        </p>
        <CapStatus v-for="c in autofilter.caps" :key="c.surfaceId" :cap="c" />

        <div v-if="sources.length > 0" class="flex flex-wrap items-center gap-1 text-xs">
          <span class="mr-1 text-muted-foreground">Voir les filtres de</span>
          <Button v-for="s in sources" :key="s.id" size="xs" variant="outline" @click="openFilters(s)">{{ s.name }}</Button>
        </div>
        <template v-if="autofilter.timbre">
          <p class="text-xs text-muted-foreground">
            Les FIR exportés portent aussi le timbre de la target, le même pour toutes les boîtes. Ils sont baissés de
            {{ decimal(autofilter.timbre.headroomDb) }} dB pour ne jamais amplifier : baisse d'autant les voies sans FIR,
            subs compris.
          </p>
          <div class="text-xs">
            <h3 class="flex items-center font-medium">
              IIR sous {{ formatHz(scene.autofilter.firMinHz) }}
              <InfoTip text="À mettre sur l'entrée de chaque enceinte réglée, donc sur toutes ses voies. Filtres du second ordre en série, calculés de 100 Hz à la Fmin des FIR. Cloche : fréquence au centre, Q défini par la largeur à la moitié du gain en dB, le même en bosse et en creux. Low shelf : gain du plateau dans le grave, fréquence à mi-gain. Si ton processeur définit le Q autrement, règle la largeur en octaves ou charge les coefficients de la notice d'export." />
            </h3>
            <p v-if="autofilter.timbre.low.length === 0" class="text-muted-foreground">Rien à régler.</p>
            <table v-else class="mt-1 w-full tabular-nums">
              <thead class="text-left text-muted-foreground">
                <tr>
                  <th class="font-normal">Type</th>
                  <th class="font-normal">Fréquence</th>
                  <th class="font-normal">Gain</th>
                  <th class="font-normal">Q</th>
                  <th class="font-normal">Largeur ou pente</th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="(p, i) in autofilter.timbre.low" :key="i">
                  <td>{{ p.kind === "bell" ? "Cloche" : "Low shelf" }}</td>
                  <td>{{ formatHz(p.frequencyHz) }}</td>
                  <td>{{ formatDb(p.gainDb) }}</td>
                  <td>{{ decimal(p.q, 2) }}</td>
                  <td>{{ p.octaves === null ? "12 dB/oct" : `${decimal(p.octaves, 2)} oct` }}</td>
                </tr>
              </tbody>
            </table>
          </div>
        </template>
        <p v-if="autofilter.target?.boostLimitedFromHz" class="text-xs text-status-warn">
          La target demande plus que les +6 dB permis dès {{ formatHz(autofilter.target.boostLimitedFromHz) }}.
        </p>
        <div class="flex items-center gap-2 text-xs">
          <span class="flex flex-1 items-center text-muted-foreground">
            FIR du projet, {{ scene.autofilter.taps }} taps à {{ decimal(scene.autofilter.sampleRateHz / 1000, scene.autofilter.sampleRateHz % 1000 ? 1 : 0) }} kHz
            <InfoTip text="Un fichier texte par canal, un coefficient par ligne, avec une notice qui donne le retard à ajouter aux voies sans FIR, subs compris." />
          </span>
          <Button size="xs" variant="outline" @click="exportFirs">Exporter</Button>
        </div>
        <p v-if="exported" class="text-xs break-all" :class="exported.failed ? 'text-destructive' : 'text-muted-foreground'">
          {{ exported.text }}
        </p>
      </template>
    </template>
  </section>
</template>
