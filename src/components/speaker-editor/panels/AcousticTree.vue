<script setup lang="ts">
// Ce que l'enceinte rayonne, dans l'ordre où la prédiction s'en sert.
import { computed } from "vue";
import { MicIcon } from "@lucide/vue";
import ActionMenu from "@/components/common/ActionMenu.vue";
import { Button } from "@/components/ui/button";
import { useSpeakerEditor } from "../context";
import { plural } from "../labels";
import LayerRow from "./LayerRow.vue";

const emit = defineEmits<{ import: [folder: boolean]; start: [] }>();
const { document: doc, capture } = useSpeakerEditor();
const { data, view, selection, layers } = doc;
const measuring = capture.active;
const isSet = (id: string) => selection.value.kind === "set" && selection.value.id === id;
const isOrigin = (id: string) => selection.value.kind === "origin" && selection.value.id === id;
/** Les relevés rangés par voie. */
const ways = computed(() => {
  const names = [...new Set(data.value?.measurements.map((m) => m.way))];
  return names.map((way) => ({ way, sets: data.value!.measurements.filter((m) => m.way === way) }));
});
</script>

<template>
  <div v-if="data && view" class="flex flex-col gap-5">
    <section class="flex flex-col gap-0.5">
      <h2 class="mb-1 px-2 text-sm font-semibold">Ballons</h2>
      <LayerRow
        v-if="data.balloons" :name="data.balloons.source" :hint="data.balloons.variant ?? ''"
        :selected="selection.kind === 'balloons'" @select="selection = { kind: 'balloons' }"
      />
      <p v-else class="px-2 text-xs text-muted-foreground">La prédiction ne lit que des ballons. Sans le tien, elle en fabrique un d'après la fiche et les relevés.</p>
      <div class="mt-1.5 px-2">
        <Button size="sm" class="w-full" :disabled="doc.readingBalloons.value" @click="emit('start')">
          {{ doc.readingBalloons.value ? "Un instant…" : "Fabriquer un ballon…" }}
        </Button>
      </div>
    </section>

    <section class="flex flex-col gap-0.5">
      <h2 class="mb-1 px-2 text-sm font-semibold">Mesures</h2>
      <template v-for="w in ways" :key="w.way">
        <h3 class="px-2 pt-1 text-xs text-muted-foreground">{{ w.way || "Sans voie" }}</h3>
        <ActionMenu
          v-for="m in w.sets" :key="m.id"
          :items="() => [{ label: 'Retirer ce relevé', danger: true, run: () => doc.removeSet(m.id) }]"
        >
          <div>
            <LayerRow :name="m.name" :hint="plural(m.positions, 'point')" :selected="isSet(m.id)" @select="selection = { kind: 'set', id: m.id }" />
          </div>
        </ActionMenu>
      </template>
      <p v-if="ways.length === 0" class="px-2 text-xs text-muted-foreground">
        Un import par voie : une courbe, une coupe ou un ballon de plusieurs milliers de positions.
      </p>
      <div class="mt-1.5 flex flex-wrap gap-1.5 px-2">
        <Button size="sm" class="w-full" :variant="measuring ? 'secondary' : 'outline'" :aria-pressed="measuring" @click="measuring ? capture.close() : capture.open()">
          <MicIcon />Assistant de mesure
        </Button>
        <Button size="xs" variant="outline" class="flex-1" @click="emit('import', true)">+ Dossier</Button>
        <Button size="xs" variant="outline" class="flex-1" @click="emit('import', false)">+ Fichiers</Button>
      </div>
    </section>

    <section class="flex flex-col gap-0.5">
      <h2 class="mb-1 px-2 text-sm font-semibold">Fiche</h2>
      <LayerRow name="Acoustique déclarée" :selected="selection.kind === 'acoustics'" @select="selection = { kind: 'acoustics' }" />
    </section>

    <section class="flex flex-col gap-0.5">
      <div class="mb-1 flex items-center justify-between px-2">
        <h2 class="text-sm font-semibold">Origines acoustiques</h2>
        <Button size="xs" variant="outline" @click="doc.addOrigin">+ Ajouter</Button>
      </div>
      <LayerRow
        v-for="(o, i) in data.origins" :key="o.id" :name="o.name" :hint="String(i + 1)" :selected="isOrigin(o.id)"
        @select="selection = { kind: 'origin', id: o.id }"
      />
      <LayerRow
        v-if="view.mouth" v-model:shown="layers.wavefront" name="Front d'onde" :hint="`${Math.round(view.mouth.heightMm)} mm`"
        @select="selection = { kind: 'origin', id: data.origins[0].id }"
      />
    </section>

    <section class="flex flex-col gap-0.5">
      <h2 class="mb-1 px-2 text-sm font-semibold">Repère</h2>
      <LayerRow v-model:shown="layers.speaker" name="Enceinte" @select="layers.speaker = !layers.speaker" />
    </section>
  </div>
</template>
