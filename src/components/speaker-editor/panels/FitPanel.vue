<script setup lang="ts">
// Ce qui se monte avec cette enceinte : les attaches, les cas particuliers, et le
// résultat tel que le voit le calcul.
import { computed } from "vue";
import OptionalField from "@/components/common/OptionalField.vue";
import AttachmentFields from "@/components/part-editor/AttachmentFields.vue";
import FormSection from "@/components/part-editor/FormSection.vue";
import PairList from "@/components/part-editor/PairList.vue";
import type { BelowCompatibility } from "@/lib/types";
import { useSpeakerEditor } from "../context";

const { speaker, readonly, report } = useSpeakerEditor().document;
const make = (speakerModelId: string): BelowCompatibility => ({ speakerModelId, flown: true, stacked: true, recommendedSplay: null });
/** Une borne donnée sans l'autre : le même angle. Vider l'une oublie la plage. */
function setSplay(pair: BelowCompatibility, side: "minDeg" | "maxDeg", v: number | null) {
  if (v === null) return void (pair.recommendedSplay = null);
  const range = { minDeg: v, maxDeg: v, ...pair.recommendedSplay, [side]: v };
  pair.recommendedSplay = { minDeg: Math.min(range.minDeg, v), maxDeg: Math.max(range.maxDeg, v) };
}

const ways = (p: { flown: boolean; stacked: boolean }) => [p.flown && "vol", p.stacked && "stack"].filter(Boolean).join(" et ");
const results = computed(() => {
  const r = report.value;
  if (!r) return [];
  const speakers = (below: boolean) =>
    r.neighbours.filter((n) => n.below === below).map((n) => ({ id: n.speakerId, name: n.name, ways: ways(n), problem: r.problem && below ? null : n.problem }));
  return [
    { label: "En dessous", items: speakers(true) },
    { label: "Au-dessus", items: speakers(false) },
    { label: "Bumpers", items: r.bumpers.map((b) => ({ id: b.bumperId, name: b.bumperName, ways: ways(b), problem: b.problem })) },
  ];
});
</script>

<template>
  <div v-if="speaker" class="flex flex-col gap-4 text-sm">
    <FormSection title="Attaches" tip="Le nom du système d'accroche en haut et en bas. L'enceinte se monte avec toutes les pièces qui portent le même nom en face." :disabled="readonly">
      <AttachmentFields :part="speaker" />
    </FormSection>
    <FormSection title="Cas particuliers en dessous" tip="Passe avant les attaches : pour interdire une paire, ou donner son splay recommandé. Hors de cette plage, la jonction reste montable, elle est seulement signalée." :disabled="readonly">
      <PairList v-slot="{ pair }" :list="speaker.compatibleBelow" :readonly="readonly" :make="make">
        <div class="grid grid-cols-2 gap-2">
          <OptionalField :model-value="pair.recommendedSplay?.minDeg" label="Splay conseillé, de" unit="°" :min="0" :max="90" :step="0.5" @update:model-value="setSplay(pair, 'minDeg', $event ?? null)" />
          <OptionalField :model-value="pair.recommendedSplay?.maxDeg" label="à" unit="°" :min="0" :max="90" :step="0.5" @update:model-value="setSplay(pair, 'maxDeg', $event ?? null)" />
        </div>
      </PairList>
    </FormSection>
    <FormSection title="Ce qui se monte" tip="Dans ta bibliothèque, d'après les attaches et les cas particuliers. Les trous sont vérifiés : la barre arrière doit tomber en face.">
      <p v-if="report?.problem" class="text-xs text-status-alarm">Rien ne se calcule en dessous pour l'instant : les cotes de l'accastillage ne ferment pas.</p>
      <div v-for="g in results" :key="g.label">
        <h3 class="mb-1 text-xs text-muted-foreground">{{ g.label }}</h3>
        <div v-for="item in g.items" :key="item.id" class="py-0.5">
          <p class="flex justify-between gap-2"><span class="truncate">{{ item.name }}</span><span class="shrink-0 text-xs text-muted-foreground">{{ item.ways }}</span></p>
          <p v-if="item.problem" class="text-xs text-status-alarm">Ne se calcule pas : {{ item.problem }}</p>
        </div>
        <p v-if="g.items.length === 0" class="text-xs">Rien.</p>
      </div>
    </FormSection>
  </div>
</template>
