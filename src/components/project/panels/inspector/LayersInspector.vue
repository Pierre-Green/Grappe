<script setup lang="ts">
// Un groupe, ou plusieurs calques choisis ensemble : ce qui se règle pour tous.
import { computed } from "vue";
import { CheckIcon, MinusIcon } from "@lucide/vue";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { familyOf, type LayerFamily, type LayerState } from "../../composables/useLayers";
import { useProjectContext } from "../../context";

const { layers } = useProjectContext().project;
const ids = computed(() => layers.picked.value);
const group = computed(() => {
  const node = ids.value.length === 1 ? layers.nodes.value.get(ids.value[0]) : undefined;
  return node?.kind === "group" ? node : null;
});
const hasGroup = computed(() => ids.value.some((id) => layers.nodes.value.get(id)?.kind === "group"));
const content = computed(() => {
  const count = (family: LayerFamily, one: string, many: string) => {
    const n = layers.targets.value.filter((t) => familyOf(t.kind) === family).length;
    return n > 0 ? [`${n} ${n > 1 ? many : one}`] : [];
  };
  return [
    ...count("source", "source", "sources"), ...count("surface", "surface", "surfaces"),
    ...count("mic", "micro", "micros"), ...count("scenery", "élément 3D", "éléments 3D"),
  ].join(", ") || "Vide";
});
const acoustic = computed(() => ids.value.some((id) => layers.nodes.value.get(id)?.acoustic));
const states: { state: LayerState; label: string; on: boolean }[] = [
  { state: "hidden", label: "Affiché en 3D", on: false },
  { state: "muted", label: "Compte dans l'acoustique", on: false },
  { state: "locked", label: "Verrouillé", on: true },
];
/** Des états mêlés se montrent comme tels. */
function read({ state, on }: (typeof states)[number]): boolean | "indeterminate" {
  const share = layers.share(ids.value, state);
  return share === "some" ? "indeterminate" : (share === "all") === on;
}
</script>

<template>
  <header class="flex flex-col gap-1">
    <Input
      v-if="group" :model-value="group.name" aria-label="Nom du groupe" class="font-medium"
      @change="layers.rename(group.id, ($event.target as HTMLInputElement).value)"
    />
    <h2 v-else class="text-sm font-semibold">{{ ids.length }} calques choisis</h2>
    <p class="text-xs text-muted-foreground">{{ content }}</p>
  </header>
  <div class="flex flex-col gap-2">
    <label v-for="s in states.filter((x) => x.state !== 'muted' || acoustic)" :key="s.state" class="flex items-center gap-2 text-sm">
      <Checkbox :model-value="read(s)" @update:model-value="layers.set(ids, s.state, ($event === true) === s.on)">
        <MinusIcon v-if="read(s) === 'indeterminate'" /><CheckIcon v-else />
      </Checkbox>{{ s.label }}
    </label>
  </div>
  <div class="flex flex-wrap gap-1.5">
    <Button v-if="!group" size="xs" variant="outline" @click="layers.group(ids)">Grouper</Button>
    <Button v-if="hasGroup" size="xs" variant="outline" @click="layers.ungroup(ids)">Dégrouper</Button>
    <Button size="xs" variant="outline" @click="layers.duplicate(ids)">Dupliquer en symétrie</Button>
    <Button size="xs" variant="ghost" class="text-destructive" @click="layers.remove(ids)">Retirer</Button>
  </div>
  <p class="text-xs text-muted-foreground">Dans la vue 3D, la poignée déplace tout ensemble, sauf ce qui est verrouillé ou masqué.</p>
</template>
