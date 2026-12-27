<script setup lang="ts">
// Dire où était le micro pour chaque fichier lu, avant d'écrire le relevé.
import { computed, ref, shallowRef, watch } from "vue";
import NumField from "@/components/common/NumField.vue";
import SegmentedControl from "@/components/common/SegmentedControl.vue";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { api } from "@/lib/api";
import { plain } from "@/lib/objects";
import type { AngleAxis, AngleSource, AngleSystem, Arrangement, ImportPreview, NamedPlacement, NewSetFields } from "@/lib/types";
import { useSpeakerEditor } from "../context";
import { band, count, deg, newSetFields, plural, wholeBand } from "../labels";
import type { BalloonUse as Use } from "../useSpeakerDocument";
import BalloonUse from "./BalloonUse.vue";
import SetFields from "./SetFields.vue";

const { document: doc } = useSpeakerEditor();
const { data, selection, speakerId } = doc;
const use = ref<Use>({ make: true, alone: true });
const preview = shallowRef<ImportPreview | null>(null);
const form = ref<(NewSetFields & { placement: NamedPlacement }) | null>(null);
/** À part du formulaire, qui reste affiché pendant la fermeture. */
const open = ref(false);
const arrangement = shallowRef<Arrangement | null>(null);
const error = ref<string | null>(null);
const busy = ref<"reading" | "writing" | null>(null);
/** Tant que l'utilisateur n'y touche pas, la symétrie suit les côtés trouvés. */
let suggested: string | null = null;

async function start(folder: boolean) {
  if (busy.value) return;
  busy.value = "reading";
  const read = await doc.attempt(() => api.pickMeasurements(speakerId, folder));
  busy.value = null;
  if (!read) return;
  const { selection: s, data: d } = { selection: selection.value, data: data.value! };
  preview.value = read;
  error.value = null;
  arrangement.value = null;
  suggested = "none";
  form.value = {
    ...newSetFields(d, {
      name: read.source.replace(/\.[^.]+$/, ""), source: read.source,
      originId: s.kind === "origin" ? s.id : d.origins[0].id,
      level: read.relative ? { kind: "relative" } : { kind: "spl", inputVolts: 2.83 },
      predictionHz: wholeBand(read.bandHz),
      farField: read.relative,
    }),
    placement: read.placement,
  };
  use.value = { make: true, alone: true };
  open.value = true;
}
defineExpose({ start, busy });

let asked = 0;
watch(
  () => form.value?.placement,
  async (placement) => {
    if (!placement) return;
    const mine = ++asked;
    try {
      const now = await api.arrangeMeasurements(speakerId, plain(placement));
      if (mine !== asked || !form.value) return;
      if (form.value.symmetry === suggested) form.value.symmetry = now.symmetry;
      suggested = now.symmetry;
      // Une seule position ne dit rien de la forme.
      if (now.positions === 1) form.value.predictionHz = null;
      arrangement.value = now;
      error.value = null;
    } catch (e) {
      if (mine === asked) [arrangement.value, error.value] = [null, String(e)];
    }
  },
  { deep: true },
);

function close() {
  open.value = false;
  void api.cancelMeasurements(speakerId);
}
async function add() {
  busy.value = "writing";
  try {
    const set = await api.importMeasurements(speakerId, plain(form.value!));
    open.value = false;
    void doc.addSet(set, use.value);
  } catch (e) {
    error.value = String(e);
  }
  busy.value = null;
}

const SYSTEMS: { value: AngleSystem; label: string; angles: { label: string; help: string }[] }[] = [
  {
    value: "horizontalVertical", label: "Horizontal et vertical",
    angles: [
      { label: "Horizontal", help: "positif à gauche, 180° derrière" },
      { label: "Vertical", help: "positif en haut" },
    ],
  },
  {
    value: "offAxisRotation", label: "Hors axe et rotation",
    angles: [
      { label: "Hors axe", help: "0° de face, 180° derrière" },
      { label: "Rotation", help: "0° à gauche, 90° en haut, 180° à droite" },
    ],
  },
];
const angles = computed(() => SYSTEMS.find((s) => s.value === form.value?.placement.system)!.angles);
const choice = (a: AngleSource) => (a.kind === "column" ? String(a.index) : "fixed");
function choose(k: number, value: unknown) {
  form.value!.placement.angles[k] = value === "fixed" ? { kind: "fixed", deg: 0 } : { kind: "column", index: Number(value) };
}
const axis = (a: AngleAxis) =>
  a.count === 1 ? deg(a.min) : `${deg(a.min)} à ${deg(a.max)}${a.step ? `, pas de ${deg(Math.round(a.step * 100) / 100)}` : ""} : ${count(a.count)} valeurs`;

/** Sans symétrie, un tour incomplet laisse un trou. */
const gap = computed(() => {
  const a = arrangement.value;
  if (!a || form.value?.placement.system !== "offAxisRotation" || a.axes.some((x) => x.count < 3)) return null;
  const covered = a.axes[1].max - a.axes[1].min + (a.axes[1].step ?? 0);
  const needed = { none: 360, leftRight: 180, topBottom: 180, quarter: 90 }[form.value.symmetry];
  return covered < needed - 0.1 ? `Avec cette symétrie, il faut une rotation de ${needed}° : la partie non mesurée restera vide.` : null;
});
</script>

<template>
  <Dialog :open="open" @update:open="$event || busy || close()">
    <DialogContent class="max-h-[90vh] overflow-y-auto sm:max-w-3xl">
      <DialogHeader>
        <DialogTitle>Importer {{ plural(preview?.curves ?? 0, "courbe") }}</DialogTitle>
        <DialogDescription v-if="preview">
          {{ preview.source }} · {{ band(preview.bandHz) }} · {{ preview.hasPhase ? "avec phase" : "sans phase" }}
        </DialogDescription>
      </DialogHeader>
      <div v-if="form && preview" class="grid grid-cols-2 gap-6 text-sm">
        <section class="flex min-w-0 flex-col gap-3">
          <h3 class="font-semibold">Où était le micro</h3>
          <p class="text-xs text-muted-foreground">
            Les angles viennent des nombres dans les noms, comme « <span class="break-all">{{ preview.firstName }}</span> ».
          </p>
          <SegmentedControl v-model="form.placement.system" label="Sens des angles" :options="SYSTEMS" />
          <div v-for="(a, k) in angles" :key="k" class="flex flex-col gap-1">
            <Label class="text-xs text-muted-foreground">{{ a.label }} : {{ a.help }}</Label>
            <div class="grid grid-cols-[1fr_6rem] items-end gap-2">
              <Select :model-value="choice(form.placement.angles[k])" @update:model-value="choose(k, $event)">
                <SelectTrigger class="w-full" :aria-label="a.label"><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem v-for="(c, i) in preview.columns" :key="i" :value="String(i)">
                    « {{ c.label || `nombre ${i + 1}` }} » : {{ c.min === c.max ? c.min : `${c.min} à ${c.max}` }}
                  </SelectItem>
                  <SelectItem value="fixed">Toujours le même</SelectItem>
                </SelectContent>
              </Select>
              <NumField
                v-if="form.placement.angles[k].kind === 'fixed'" label="Angle" unit="°" :step="1" :min="-360" :max="360"
                :model-value="(form.placement.angles[k] as { deg: number }).deg" @update:model-value="form.placement.angles[k] = { kind: 'fixed', deg: $event }"
              />
            </div>
          </div>
          <NumField v-model="form.placement.distanceM" label="Distance du micro" unit="m" :step="0.1" :min="0.001" :max="1000" />
          <dl v-if="arrangement" class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 rounded-lg bg-muted p-3 text-xs tabular-nums">
            <template v-for="(a, k) in angles" :key="k">
              <dt class="text-muted-foreground">{{ a.label }}</dt><dd>{{ axis(arrangement.axes[k]) }}</dd>
            </template>
            <dt class="text-muted-foreground">Total</dt><dd>{{ plural(arrangement.positions, "position") }}</dd>
          </dl>
          <p v-if="arrangement && arrangement.duplicates > 0" class="text-xs text-status-warn">
            {{ plural(arrangement.duplicates, "courbe") }} à la même place qu'une autre : vérifie les colonnes.
          </p>
          <p v-if="gap" class="text-xs text-status-warn">{{ gap }}</p>
        </section>
        <section class="flex min-w-0 flex-col gap-3">
          <h3 class="font-semibold">Ce qui a été mesuré</h3>
          <SetFields v-model="form" v-model:axis="form.axis" :band-hz="preview.bandHz" :axis-only="arrangement?.positions === 1" />
          <BalloonUse v-model="use" :way="form.way" />
          <details v-if="preview.errors.length > 0" class="text-xs">
            <summary class="cursor-pointer text-status-warn">{{ plural(preview.errors.length, "fichier") }} laissé(s) de côté</summary>
            <ul class="mt-1 max-h-28 overflow-y-auto text-muted-foreground">
              <li v-for="e in preview.errors.slice(0, 100)" :key="e.file">{{ e.file }} : {{ e.reason }}</li>
            </ul>
          </details>
        </section>
      </div>
      <p v-if="error" role="alert" class="text-xs text-destructive">{{ error }}</p>
      <DialogFooter>
        <Button variant="ghost" :disabled="!!busy" @click="close">Annuler</Button>
        <Button :disabled="!!busy || !arrangement" @click="add">{{ busy ? "Écriture…" : use.make ? "Importer et fabriquer" : "Importer" }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
