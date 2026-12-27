<script setup lang="ts">
// Clic droit sur le contenu. Les lignes sont demandées à l'ouverture : elles
// dépendent de ce qui est sous le curseur.
import { shallowRef } from "vue";
import { ContextMenuContent, ContextMenuPortal, ContextMenuRoot, ContextMenuTrigger } from "reka-ui";
import type { MenuItem } from "@/lib/menu";
import MenuItems from "./MenuItems.vue";
import { MENU_PANEL } from "./menuPanel";

const props = defineProps<{ items: () => MenuItem[] }>();
const shown = shallowRef<MenuItem[]>([]);
</script>

<template>
  <ContextMenuRoot @update:open="$event && (shown = props.items())">
    <ContextMenuTrigger as-child><slot /></ContextMenuTrigger>
    <ContextMenuPortal>
      <ContextMenuContent :class="MENU_PANEL" @close-auto-focus.prevent><MenuItems :items="shown" /></ContextMenuContent>
    </ContextMenuPortal>
  </ContextMenuRoot>
</template>
