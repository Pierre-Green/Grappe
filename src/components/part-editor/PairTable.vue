<script setup lang="ts">
// Une liste de couples de nombres : des trous, un profil, un relevé. Une valeur part
// au calcul quand on quitte la case, jamais au milieu de la frappe.
import { XIcon } from "@lucide/vue";
import { Button } from "@/components/ui/button";

type Pair = [number, number];
const props = defineProps<{
  columns: [string, string];
  /** Nom de chaque ligne ; à défaut, son numéro. */
  names?: string[];
  /** Nombre de lignes imposé. */
  fixed?: boolean;
  /** Se lit dans l'ordre de la première colonne. */
  sorted?: boolean;
  min?: number;
  readonly?: boolean;
  /** Ce qu'on ajoute quand la liste est vide, puis le décalage d'une ligne à l'autre. */
  first?: Pair;
  step?: Pair;
}>();
const pairs = defineModel<Pair[]>({ required: true });
const selected = defineModel<number | null>("selected", { default: null });

const inOrder = (list: Pair[]) => (props.sorted ? [...list].sort((a, b) => a[0] - b[0]) : list);
function set(row: number, column: number, e: Event) {
  const field = e.target as HTMLInputElement;
  if (!Number.isFinite(field.valueAsNumber)) return void (field.value = String(pairs.value[row][column]));
  const next = pairs.value.map((p, i): Pair => (i !== row ? p : column ? [p[0], field.valueAsNumber] : [field.valueAsNumber, p[1]]));
  pairs.value = inOrder(next);
}
function add() {
  const last = pairs.value[pairs.value.length - 1];
  const [dx, dy] = props.step ?? [0, 0];
  pairs.value = [...pairs.value, last ? [last[0] + dx, last[1] + dy] : (props.first ?? [0, 0])];
  selected.value = pairs.value.length - 1;
}
function remove(row: number) {
  pairs.value = pairs.value.filter((_, i) => i !== row);
  selected.value = null;
}
</script>

<template>
  <div class="flex flex-col gap-1.5">
    <table v-if="pairs.length > 0" class="w-full text-xs tabular-nums">
      <thead>
        <tr class="text-left text-muted-foreground">
          <th class="w-8 pb-1 font-normal"><span class="sr-only">Ligne</span></th>
          <th v-for="c in columns" :key="c" class="pb-1 pl-1.5 font-normal">{{ c }}</th>
          <th class="w-6"><span class="sr-only">Retirer</span></th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="(pair, i) in pairs" :key="i" :class="selected === i ? 'bg-accent' : ''" @focusin="selected = i" @click="selected = i">
          <td class="pr-1 whitespace-nowrap text-muted-foreground" :class="names ? '' : 'pl-1.5'">{{ names?.[i] ?? i + 1 }}</td>
          <td v-for="c in [0, 1]" :key="c" class="p-0.5">
            <input
              type="number" step="any" :value="pair[c]" :readonly="readonly" :aria-label="`${columns[c]}, ${names?.[i] ?? `ligne ${i + 1}`}`"
              class="h-7 w-full min-w-0 rounded-md border border-transparent bg-transparent px-1.5 hover:border-input focus:border-ring focus:outline-none"
              @change="set(i, c, $event)"
            />
          </td>
          <td>
            <button
              v-if="!fixed && !readonly && pairs.length > (min ?? 0)" type="button" class="rounded p-1 text-muted-foreground hover:text-destructive"
              :aria-label="`Retirer la ligne ${i + 1}`" @click.stop="remove(i)"
            >
              <XIcon class="size-3.5" />
            </button>
          </td>
        </tr>
      </tbody>
    </table>
    <p v-else class="text-xs text-muted-foreground">Aucun.</p>
    <Button v-if="!fixed && !readonly" size="xs" variant="outline" class="self-start" @click="add">+ Ajouter</Button>
  </div>
</template>
