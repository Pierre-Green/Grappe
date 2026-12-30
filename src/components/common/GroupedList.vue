<script setup lang="ts">
// Une liste rangée par familles, avec son menu au clic droit.
import { computed } from "vue";
import type { MenuItem } from "@/lib/menu";
import ActionMenu from "./ActionMenu.vue";

export interface ListItem {
  id: string;
  name: string;
  hint?: string;
}
export interface ListGroup {
  /** Le titre au-dessus de la famille, écrit une fois pour toutes celles qui le partagent. */
  title?: string;
  label: string;
  items: ListItem[];
  /** Ce qu'on dit quand la famille est vide ; sans texte, elle est masquée. */
  empty?: string;
}

const props = defineProps<{ groups: ListGroup[]; selected: string | null; menu?: (id: string) => MenuItem[] }>();
const emit = defineEmits<{ select: [id: string]; open: [id: string] }>();
const visible = computed(() => props.groups.filter((g) => g.items.length > 0 || g.empty));
</script>

<template>
  <div class="flex flex-col gap-4">
    <section v-for="(g, i) in visible" :key="`${g.title}/${g.label}`">
      <h2 v-if="g.title && g.title !== visible[i - 1]?.title" class="mb-3 border-b border-border px-2 pb-1.5 text-lg font-semibold" :class="i > 0 ? 'pt-4' : ''">{{ g.title }}</h2>
      <h3 class="mb-1 flex items-center justify-between px-2 font-semibold" :class="g.title ? 'text-sm' : 'text-xs text-muted-foreground'">
        {{ g.label }}<span class="text-xs font-normal text-muted-foreground tabular-nums">{{ g.items.length || "" }}</span>
      </h3>
      <component
        :is="menu ? ActionMenu : 'div'" v-for="item in g.items" :key="item.id"
        v-bind="menu ? { items: () => menu!(item.id) } : {}"
      >
        <div
          class="flex items-center gap-2 rounded-md px-2 py-1 text-sm hover:bg-accent"
          :class="item.id === selected ? 'bg-accent text-accent-foreground' : ''"
        >
          <slot name="before" :item="item" />
          <button class="min-w-0 flex-1 text-left" @click="emit('select', item.id)" @dblclick="emit('open', item.id)">
            <span class="block truncate">{{ item.name }}</span>
            <span v-if="item.hint" class="block truncate text-xs text-muted-foreground">{{ item.hint }}</span>
          </button>
          <slot name="after" :item="item" />
        </div>
      </component>
      <p v-if="g.items.length === 0" class="px-2 text-xs text-muted-foreground">{{ g.empty }}</p>
    </section>
  </div>
</template>
