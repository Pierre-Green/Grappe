<script setup lang="ts">
// « Données Ansys » : tout ce qu'il faut saisir dans Mechanical pour la grappe
// telle qu'éditée, dans le repère CAO du bumper. Le cas de charge vient en
// entier de `grappe-rigging` (`ansys_export`) : ici on ne fait que formater.

import { computed, ref } from "vue";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useCatalog } from "@/composables/useCatalog";
import { api } from "@/lib/api";
import type { AnsysLoadCase, Cluster, Vec3 } from "@/lib/types";

const props = defineProps<{ cluster: Cluster }>();

const { equipment } = useCatalog();
const open = ref(false);
const data = ref<AnsysLoadCase | null>(null);
const error = ref<string | null>(null);
const message = ref<string | null>(null);
const generatedAt = ref<Date>(new Date());
// Séparateur décimal du texte copié : Ansys sous Windows en français peut
// attendre la virgule, à vérifier sur le poste.
const comma = ref(false);

async function show() {
  open.value = true;
  error.value = null;
  message.value = null;
  data.value = null;
  generatedAt.value = new Date();
  try {
    data.value = await api.computeAnsysExport(props.cluster, equipment());
  } catch (e) {
    error.value = String(e);
  }
}

// Arrondi d'affichage seulement : le JSON garde la précision complète. Un
// résidu de 1e-12 N s'affiche 0,0, jamais −0,0.
function num(v: number, digits = 1): string {
  const rounded = Number(v.toFixed(digits));
  const s = (rounded === 0 ? 0 : rounded).toFixed(digits);
  return comma.value ? s.replace(".", ",") : s;
}

function vec(v: Vec3 | null, digits = 1): string[] {
  return v ? v.map((x) => num(x, digits)) : ["", "", ""];
}

function norm(v: Vec3): number {
  return Math.hypot(v[0], v[1], v[2]);
}

const activeHoles = computed(() => {
  const d = data.value;
  if (!d) return "";
  const holes = [d.fixedHole, d.forcedHole].filter((h) => h !== null);
  return holes.map((h) => `${h!.number} (${h!.label})`).join(" + ");
});

// Les trous dans la tolérance, puis les 5 plus proches au-delà.
const shownTiltOptions = computed(() => {
  const options = data.value?.tiltOptions ?? [];
  const within = options.filter((o) => o.withinTolerance);
  return [...within, ...options.filter((o) => !o.withinTolerance).slice(0, 5)];
});

const comparisonDisplayed = computed(
  () => data.value !== null && Math.abs(data.value.comparison.kDyn - data.value.kDyn) > 1e-9,
);

async function copyTable() {
  const d = data.value;
  if (!d) return;
  const header = ["Objet", "Type Ansys", "Scoping", "X (mm)", "Y (mm)", "Z (mm)", "Cx", "Cy", "Cz", "Unité", "Mx (N·mm)", "Note"];
  const lines = d.objects.map((o) =>
    [
      o.object,
      o.ansysType,
      o.scoping,
      ...vec(o.positionMm, 3),
      ...vec(o.components, 1),
      o.unit ?? "",
      o.momentNmm ? num(o.momentNmm[0], 0) : "",
      o.note ?? "",
    ].join("\t"),
  );
  await navigator.clipboard.writeText([header.join("\t"), ...lines].join("\n"));
  message.value = "Tableau copié.";
}

async function exportJson() {
  try {
    const slug = props.cluster.name.replace(/[^\p{L}\p{N}]+/gu, "-").toLowerCase() || "grappe";
    const date = new Date().toISOString().slice(0, 10);
    const path = await api.exportAnsysJson(props.cluster, equipment(), `sa303-ansys-${slug}-${date}.json`);
    message.value = path ? `Exporté : ${path}` : null;
  } catch (e) {
    error.value = String(e);
  }
}
</script>

<template>
  <Button variant="outline" size="sm" class="mt-2 w-full" @click="show">Données Ansys</Button>

  <Dialog v-model:open="open">
    <DialogContent class="max-h-[90vh] overflow-y-auto sm:max-w-5xl">
      <DialogHeader>
        <DialogTitle>Données Ansys — {{ cluster.name || "grappe sans nom" }}</DialogTitle>
        <DialogDescription>
          Modèle du bumper seul, repère CAO du STEP. mm, N, mm/s², N·mm.
        </DialogDescription>
      </DialogHeader>

      <p v-if="error" class="text-sm text-destructive">{{ error }}</p>
      <p v-else-if="!data" class="text-sm text-muted-foreground">Calcul…</p>

      <div v-if="data" class="flex flex-col gap-5 text-sm">
        <div v-if="data.warnings.length" class="flex flex-col gap-1">
          <div
            v-for="(w, i) in data.warnings"
            :key="i"
            class="rounded-md border border-status-alarm/50 bg-status-alarm/10 px-3 py-1.5 text-status-alarm"
          >
            {{ w }}
          </div>
        </div>

        <!-- 1. En-tête -->
        <section class="flex gap-6">
          <dl class="grid flex-1 grid-cols-[auto_1fr] gap-x-4 gap-y-0.5">
            <dt class="text-muted-foreground">Configuration</dt>
            <dd>{{ data.config }}</dd>
            <dt class="text-muted-foreground">Date</dt>
            <dd>{{ generatedAt.toLocaleString("fr-FR") }}</dd>
            <dt class="text-muted-foreground">k_dyn</dt>
            <dd>{{ num(data.kDyn, 2) }}</dd>
            <dt class="text-muted-foreground">θ (assiette)</dt>
            <dd>{{ num(data.thetaDeg, 2) }}° <span class="text-xs text-muted-foreground">({{ data.thetaConvention }})</span></dd>
            <dt class="text-muted-foreground">Accroche</dt>
            <dd>
              {{ data.support === "bar" ? `Barre ${data.barMountLabel ?? ""} — ` : "" }}{{ activeHoles }}
            </dd>
            <dt class="text-muted-foreground">Bumper</dt>
            <dd>{{ num(data.bumperMassKg, 2) }} kg, CG ({{ vec(data.bumperCgMm, 2).join(" ; ") }}) mm</dd>
            <template v-if="data.barCgMm">
              <dt class="text-muted-foreground">Barre de déport</dt>
              <dd>{{ num(data.barMassKg, 2) }} kg, CG ({{ vec(data.barCgMm, 2).join(" ; ") }}) mm</dd>
            </template>
          </dl>
          <!-- Repère CAO, vu de côté (+X vers l'observateur) -->
          <svg viewBox="0 0 180 110" class="h-28 w-44 shrink-0 text-foreground">
            <rect x="30" y="50" width="120" height="20" fill="none" stroke="currentColor" stroke-width="1.5" />
            <text x="22" y="64" font-size="9" fill="currentColor" text-anchor="end">AV</text>
            <text x="156" y="64" font-size="9" fill="currentColor">AR</text>
            <line x1="20" y1="95" x2="60" y2="95" stroke="currentColor" />
            <line x1="20" y1="95" x2="20" y2="80" stroke="currentColor" />
            <text x="63" y="98" font-size="9" fill="currentColor">Y</text>
            <text x="16" y="77" font-size="9" fill="currentColor">Z</text>
            <path d="M 120 30 A 40 40 0 0 0 60 30" fill="none" stroke="currentColor" stroke-dasharray="3 2" />
            <path d="M 60 30 l 2 -6 l 4 5" fill="none" stroke="currentColor" />
            <text x="90" y="18" font-size="9" fill="currentColor" text-anchor="middle">θ &gt; 0 : l'avant descend</text>
          </svg>
        </section>

        <!-- 2. Objets Ansys -->
        <section>
          <div class="mb-1 flex items-center justify-between">
            <h4 class="font-semibold">Objets Ansys</h4>
            <label class="flex items-center gap-1.5 text-xs text-muted-foreground">
              <input v-model="comma" type="checkbox" /> virgule décimale
            </label>
          </div>
          <!-- Padding sur chaque cellule et nombres insécables : sans eux, les
               colonnes numériques voisines se touchent et se lisent comme un
               seul nombre. Défilement horizontal si la fenêtre est étroite. -->
          <div class="overflow-x-auto">
          <table class="w-full text-xs [&_td]:px-2 [&_th]:px-2 [&_td]:align-top">
            <thead class="text-left text-muted-foreground">
              <tr>
                <th class="py-1">Objet</th>
                <th>Type</th>
                <th>Scoping</th>
                <th class="border-l border-border text-right">X</th>
                <th class="text-right">Y</th>
                <th class="text-right">Z</th>
                <th class="border-l border-border text-right">Cx</th>
                <th class="text-right">Cy</th>
                <th class="text-right">Cz</th>
                <th class="whitespace-nowrap border-l border-border text-right">Mx (N·mm)</th>
                <th class="border-l border-border">Unité / note</th>
              </tr>
            </thead>
            <tbody class="font-mono tabular-nums">
              <tr v-for="(o, i) in data.objects" :key="i" class="border-t border-border">
                <td class="py-1 font-sans">{{ o.object }}</td>
                <td class="font-sans">{{ o.ansysType }}</td>
                <td class="whitespace-nowrap">{{ o.scoping }}</td>
                <td v-for="(c, j) in vec(o.positionMm, 2)" :key="'p' + j" class="whitespace-nowrap text-right" :class="{ 'border-l border-border': j === 0 }">{{ c }}</td>
                <td v-for="(c, j) in vec(o.components, 1)" :key="'c' + j" class="whitespace-nowrap text-right" :class="{ 'border-l border-border': j === 0 }">{{ c }}</td>
                <td class="whitespace-nowrap border-l border-border text-right">{{ o.momentNmm ? num(o.momentNmm[0], 0) : "" }}</td>
                <td class="border-l border-border font-sans">{{ [o.unit, o.note].filter(Boolean).join(" — ") }}</td>
              </tr>
            </tbody>
          </table>
          </div>
        </section>

        <!-- 3. Check-list -->
        <section>
          <h4 class="mb-1 font-semibold">Check-list d'activation</h4>
          <ul class="flex flex-col gap-0.5">
            <li v-for="(item, i) in data.checklist" :key="i" class="flex gap-2">
              <input type="checkbox" class="mt-0.5" />
              <span>{{ item }}</span>
            </li>
          </ul>
        </section>

        <!-- 4. Contrôles attendus -->
        <section>
          <h4 class="mb-1 font-semibold">Contrôles attendus à la manille fixe ({{ data.fixedHole.scoping }})</h4>
          <p class="mb-1 text-xs text-muted-foreground">
            Force Reaction = effort du support sur le bumper (+Z vers le haut). Tolérance ±1 %.
          </p>
          <table class="text-xs [&_td]:whitespace-nowrap">
            <tbody class="font-mono tabular-nums">
              <tr>
                <td class="pr-4 font-sans">Part grappe</td>
                <td v-for="(c, j) in vec(data.expectedReaction.cluster)" :key="j" class="px-2 text-right">{{ c }}</td>
                <td class="pl-3 text-right">{{ num(norm(data.expectedReaction.cluster)) }} N</td>
              </tr>
              <tr>
                <td class="pr-4 font-sans">Part bumper</td>
                <td v-for="(c, j) in vec(data.expectedReaction.bumper)" :key="j" class="px-2 text-right">{{ c }}</td>
                <td class="pl-3 text-right">{{ num(norm(data.expectedReaction.bumper)) }} N</td>
              </tr>
              <tr v-if="data.expectedReaction.bar">
                <td class="pr-4 font-sans">Part barre de déport</td>
                <td v-for="(c, j) in vec(data.expectedReaction.bar)" :key="j" class="px-2 text-right">{{ c }}</td>
                <td class="pl-3 text-right">{{ num(norm(data.expectedReaction.bar)) }} N</td>
              </tr>
              <tr v-if="data.expectedReaction.secondShackle">
                <td class="pr-4 font-sans">Seconde manille</td>
                <td v-for="(c, j) in vec(data.expectedReaction.secondShackle)" :key="j" class="px-2 text-right">{{ c }}</td>
                <td class="pl-3 text-right">{{ num(norm(data.expectedReaction.secondShackle)) }} N</td>
              </tr>
              <tr class="border-t border-border font-semibold">
                <td class="pr-4 font-sans">Total</td>
                <td v-for="(c, j) in vec(data.expectedReaction.total)" :key="j" class="px-2 text-right">{{ c }}</td>
                <td class="pl-3 text-right">{{ num(data.expectedReaction.totalN) }} N</td>
              </tr>
              <tr>
                <td class="pr-4 font-sans">Moment Reaction</td>
                <td v-for="(c, j) in vec(data.expectedReaction.moment, 0)" :key="j" class="px-2 text-right">{{ c }}</td>
                <td class="pl-3 text-right font-sans">
                  ≈ 0 (&lt; {{ num(data.expectedReaction.momentToleranceNmm, 0) }} N·mm)
                </td>
              </tr>
              <tr class="text-muted-foreground">
                <td class="pr-4 font-sans">Résidus ΣF (N)</td>
                <td v-for="(c, j) in data.residuals.sumF" :key="j" class="px-2 text-right">{{ c.toExponential(1) }}</td>
              </tr>
              <tr class="text-muted-foreground">
                <td class="pr-4 font-sans">Résidus ΣM (N·mm)</td>
                <td v-for="(c, j) in data.residuals.sumM" :key="j" class="px-2 text-right">{{ c.toExponential(1) }}</td>
              </tr>
            </tbody>
          </table>
          <p class="mt-1 text-xs text-muted-foreground">
            Répartition gauche/droite attendue : barres r = l (écart &lt; 2 % dans Ansys).
            <template v-if="comparisonDisplayed">
              À k_dyn = {{ num(data.comparison.kDyn, 1) }} : réaction {{ num(data.comparison.reactionTotalN) }} N,
              accélération ({{ vec(data.comparison.acceleration).join(" ; ") }}) mm/s².
            </template>
          </p>
        </section>

        <section v-if="data.tiltOptions.length">
          <h4 class="mb-1 font-semibold">Trous pour l'assiette visée</h4>
          <ul class="text-xs">
            <li
              v-for="o in shownTiltOptions"
              :key="o.label"
              :class="o.withinTolerance ? '' : 'text-muted-foreground'"
            >
              {{ o.label }} (n° {{ o.holeNumber }}) : θ = {{ num(o.tiltDeg, 2) }}°, écart
              {{ num(o.errorDeg, 2) }}°
            </li>
          </ul>
        </section>

        <div class="flex items-center gap-2">
          <Button size="sm" variant="outline" @click="copyTable">Copier le tableau</Button>
          <Button size="sm" variant="outline" @click="exportJson">Exporter JSON</Button>
          <span v-if="message" class="text-xs text-muted-foreground">{{ message }}</span>
        </div>
      </div>
    </DialogContent>
  </Dialog>
</template>
