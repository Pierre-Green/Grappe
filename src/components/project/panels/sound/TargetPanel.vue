<script setup lang="ts">
// Target du projet : le groupe, le niveau voulu et sa baisse avec la distance.
import { computed } from "vue";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { api } from "@/lib/api";
import NumField from "@/components/common/NumField.vue";
import { useProjectContext } from "../../context";

const NONE = "none";
const { project, prediction } = useProjectContext();
const { scene } = project;
const targets = computed(() => project.catalog.targets.value);
const { result } = prediction;

const group = computed(() => targets.value.find((g) => g.id === scene.value?.target?.groupId));

/** Le projet a sa copie : la modifier dans la bibliothèque ne le change pas. */
const differs = computed(() => project.differences.value.some((d) => d.id === group.value?.id));

function choose(id: string) {
  if (!scene.value) return;
  const found = targets.value.find((g) => g.id === id);
  if (!found) {
    scene.value.target = null;
    return;
  }
  // Changer de style propose le niveau médian du groupe, garde le reste.
  const levels = found.curves.map((c) => c.levelDba).sort((a, b) => a - b);
  const before = scene.value.target;
  scene.value.target = {
    groupId: id,
    levelDba: levels[Math.floor(levels.length / 2)],
    referenceM: before?.referenceM ?? 20,
    dropPerDoublingDb: before?.dropPerDoublingDb ?? 6,
  };
}

const rows = computed(() =>
  (result.value?.surfaces ?? []).flatMap((s) => {
    const surface = scene.value?.surfaces.find((x) => x.id === s.id);
    return s.target && surface
      ? [{ id: s.id, name: surface.name, edges: s.target.edgesDba, imposed: surface.targetLevelsDba !== null }]
      : [];
  }),
);
/** Un niveau hors du groupe reprend la forme de la courbe la plus proche. */
const outside = computed(() => {
  const levels = group.value?.curves.map((c) => c.levelDba) ?? [];
  const [lo, hi] = [Math.min(...levels), Math.max(...levels)];
  return rows.value.some((r) => r.edges.some((l) => l < lo - 0.5 || l > hi + 0.5)) ? { lo, hi } : null;
});
const whole = (v: number) => Math.round(v);
</script>

<template>
  <section v-if="scene" class="flex flex-col gap-2">
    <div class="flex items-center justify-between">
      <h2 class="flex items-center text-sm font-semibold">
        Target
        <InfoTip text="L'équilibre tonal voulu. Les subs perdent toujours du niveau avec la distance : à chaque place correspond donc la courbe du groupe pour ce niveau. C'est elle qui dit de combien l'avant peut être plus fort que le fond : l'autofilter accepte tout, du même niveau partout jusqu'à cette target, et ne corrige que ce qui en sort. Sans sub dans le projet, on en suppose au pied de chaque grappe." />
      </h2>
      <button class="text-xs text-primary hover:underline" @click="api.openLibrary('targets')">Modifier les targets</button>
    </div>
    <Select :model-value="scene.target?.groupId ?? NONE" @update:model-value="choose(String($event))">
      <SelectTrigger class="w-full" aria-label="Groupe de targets"><SelectValue placeholder="Target supprimée" /></SelectTrigger>
      <SelectContent>
        <SelectItem :value="NONE">Aucune (niveau régulier)</SelectItem>
        <SelectItem v-for="g in targets" :key="g.id" :value="g.id">{{ g.name }}</SelectItem>
      </SelectContent>
    </Select>
    <template v-if="scene.target">
      <p v-if="!group" role="alert" class="text-xs text-destructive">
        Cette target n'est plus dans la bibliothèque : choisis-en une autre.
      </p>
      <p v-else-if="differs" class="text-xs text-muted-foreground">
        La bibliothèque a une autre version de cette target.
        <button class="text-primary hover:underline" @click="project.updateEquipment([group.id])">Mettre à jour</button>
      </p>
      <div class="grid grid-cols-2 gap-2">
        <NumField v-model="scene.target.levelDba" label="Niveau voulu, dB(A)" :step="1" :min="50" :max="130" />
        <NumField v-model="scene.target.referenceM" label="À la distance de" unit="m" :step="1" :min="1" :max="500" />
        <NumField v-model="scene.target.dropPerDoublingDb" label="Baisse des subs" unit="dB/×2" :step="0.5" :min="0" :max="6" />
      </div>
      <dl v-if="rows.length > 0" class="grid grid-cols-[1fr_auto] gap-x-2 gap-y-1 text-xs tabular-nums">
        <template v-for="r in rows" :key="r.id">
          <dt class="truncate text-muted-foreground">{{ r.name }}{{ r.imposed ? " (imposé)" : "" }}</dt>
          <dd>{{ whole(r.edges[0]) }} → {{ whole(r.edges[1]) }} dB(A)</dd>
        </template>
      </dl>
      <p v-if="outside" class="text-xs text-muted-foreground">
        Le groupe couvre {{ outside.lo }} à {{ outside.hi }} dB(A) : au-delà, sa courbe la plus proche est gardée.
      </p>
    </template>
  </section>
</template>
