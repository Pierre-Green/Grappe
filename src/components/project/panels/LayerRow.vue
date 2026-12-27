<script setup lang="ts">
// Une ligne de calque : l'œil et le haut-parleur à gauche, le nom, une lecture courte, le verrou.
import { computed, nextTick, useTemplateRef, watch } from "vue";
import {
  BanIcon, BoxIcon, BrickWallIcon, ChevronRightIcon, EyeIcon, EyeOffIcon, FolderIcon, FolderOpenIcon, LockIcon, LockOpenIcon, MicIcon, Rows3Icon,
  SpeakerIcon, UsersIcon, Volume2Icon, VolumeOffIcon,
} from "@lucide/vue";
import type { Surface } from "@/lib/types";
import type { LayerNode, LayerState } from "../composables/useLayers";
import { useProjectContext } from "../context";

const props = defineProps<{ node: LayerNode; error?: string | null }>();
const emit = defineEmits<{ press: [state: LayerState, e: PointerEvent]; flip: [state: LayerState]; fold: [] }>();
const { layers } = useProjectContext().project;

const picked = computed(() => layers.picked.value.includes(props.node.id));
const off = (state: LayerState) => props.node.own[state] || props.node.inherited[state];
const icon = computed(() => {
  const { kind, layer, id } = props.node;
  if (kind === "group") return layer.group!.collapsed ? FolderIcon : FolderOpenIcon;
  if (kind === "array") return Rows3Icon;
  if (kind === "cabinet") return SpeakerIcon;
  if (kind === "mic") return MicIcon;
  if (kind === "scenery") return BoxIcon;
  return { audience: UsersIcon, wall: BrickWallIcon, avoid: BanIcon }[(layers.object(id) as Surface).role];
});
const columns = computed(() => {
  const { own, inherited, name } = props.node;
  return [
    {
      state: "hidden" as const, icon: own.hidden ? EyeOffIcon : EyeIcon, dim: inherited.hidden,
      label: `${own.hidden ? "Afficher" : "Masquer"} ${name}`,
      title: `${own.hidden ? "Afficher en 3D" : "Masquer en 3D"}, sans changer le calcul. Alt+clic : afficher seul.`,
    },
    {
      state: "muted" as const, icon: own.muted ? VolumeOffIcon : Volume2Icon, dim: inherited.muted,
      label: `${own.muted ? "Compter" : "Ne pas compter"} ${name} dans l'acoustique`,
      title: `${own.muted ? "Compter dans l'acoustique" : "Exclure de l'acoustique"}. Alt+clic : garder seul.`,
    },
  ];
});

const field = useTemplateRef<HTMLInputElement>("field");
const editing = computed(() => layers.renaming.value === props.node.id);
watch(editing, async (now) => {
  if (!now) return;
  await nextTick();
  // Demandé depuis un menu : il garde le clavier jusqu'à sa fermeture complète.
  while (editing.value && document.querySelector("[role=menu]")) await new Promise((done) => setTimeout(done, 20));
  field.value?.focus();
  field.value?.select();
}, { immediate: true });
/** Échap ferme sans garder ; quitter le champ garde. */
function finish(keep: boolean) {
  if (!editing.value) return;
  if (keep) layers.rename(props.node.id, field.value!.value);
  layers.renaming.value = null;
}
</script>

<template>
  <div
    role="treeitem" :data-layer="node.id" :aria-level="node.parents.length + 1" :aria-selected="picked" :aria-label="node.name"
    :aria-expanded="node.layer.group ? !node.layer.group.collapsed : undefined"
    class="group/row relative rounded-md text-sm select-none"
    :class="picked ? 'bg-accent text-accent-foreground' : 'hover:bg-accent/50'"
  >
    <div class="flex h-7 items-center">
      <button
        v-for="c in columns" :key="c.state" type="button" :disabled="c.state === 'muted' && !node.acoustic" tabindex="-1" data-toggle :data-state-column="c.state"
        class="flex h-7 w-6 shrink-0 items-center justify-center hover:text-foreground disabled:invisible"
        :class="node.own[c.state] ? 'text-status-warn' : c.dim ? 'text-muted-foreground opacity-35' : 'text-muted-foreground'"
        :aria-label="c.label" :aria-pressed="!node.own[c.state]" :title="c.title"
        @pointerdown.stop.left="emit('press', c.state, $event)" @click.stop="$event.detail === 0 && emit('flip', c.state)"
      >
        <component :is="c.icon" class="size-3.5" />
      </button>
      <span class="shrink-0" :style="{ width: `${4 + node.parents.length * 12}px` }" />
      <button
        v-if="node.layer.group" type="button" tabindex="-1" data-toggle class="flex h-7 w-4 shrink-0 items-center justify-center text-muted-foreground"
        :aria-label="`${node.layer.group.collapsed ? 'Ouvrir' : 'Replier'} ${node.name}`" @click.stop="emit('fold')" @pointerdown.stop
      >
        <ChevronRightIcon class="size-3.5 transition-transform" :class="node.layer.group.collapsed ? '' : 'rotate-90'" />
      </button>
      <span v-else class="w-4 shrink-0" />
      <component :is="icon" class="mr-1.5 size-3.5 shrink-0 text-muted-foreground" :class="off('hidden') || off('muted') ? 'opacity-50' : ''" />
      <input
        v-if="editing" ref="field" :value="node.name" aria-label="Nom" data-toggle
        class="h-6 min-w-0 flex-1 rounded border border-ring bg-background px-1 text-sm select-text outline-none"
        @keydown.enter.stop.prevent="finish(true)" @keydown.esc.stop.prevent="finish(false)" @keydown.stop @blur="finish(true)" @pointerdown.stop
      />
      <template v-else>
        <span
          class="min-w-0 flex-1 truncate" :title="node.name"
          :class="[node.layer.group ? 'font-medium' : '', off('hidden') || off('muted') ? 'text-muted-foreground' : '']"
        >{{ node.name }}</span>
        <span class="ml-2 shrink-0 text-xs text-muted-foreground tabular-nums"><slot /></span>
      </template>
      <button
        type="button" tabindex="-1" data-toggle class="flex h-7 w-6 shrink-0 items-center justify-center text-muted-foreground hover:text-foreground"
        :class="node.own.locked ? '' : node.inherited.locked ? 'opacity-35' : 'opacity-0 group-hover/row:opacity-60 focus-visible:opacity-100'"
        :aria-label="`${node.own.locked ? 'Déverrouiller' : 'Verrouiller'} ${node.name}`" :aria-pressed="node.own.locked"
        :title="node.own.locked ? 'Déverrouiller' : 'Verrouiller : ne se déplace et ne se retire plus'"
        @pointerdown.stop.left="emit('press', 'locked', $event)" @click.stop="$event.detail === 0 && emit('flip', 'locked')"
      >
        <component :is="off('locked') ? LockIcon : LockOpenIcon" class="size-3" />
      </button>
    </div>
    <p v-if="error" class="px-2 pb-1.5 text-xs text-destructive">{{ error }}</p>
  </div>
</template>
