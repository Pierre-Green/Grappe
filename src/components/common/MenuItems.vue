<script setup lang="ts">
// Les lignes d'un menu contextuel, sous-menus compris.
import { CheckIcon, ChevronRightIcon } from "@lucide/vue";
import {
  ContextMenuItem, ContextMenuPortal, ContextMenuSeparator, ContextMenuSub, ContextMenuSubContent, ContextMenuSubTrigger,
} from "reka-ui";
import type { MenuItem } from "@/lib/menu";
import { MENU_PANEL } from "./menuPanel";

defineProps<{ items: MenuItem[] }>();
const row =
  "flex cursor-default items-center gap-2 rounded-md px-2 py-1.5 outline-none select-none data-highlighted:bg-accent data-highlighted:text-accent-foreground data-disabled:text-muted-foreground";
</script>

<template>
  <template v-for="(item, i) in items" :key="i">
    <ContextMenuSeparator v-if="item.separated && i > 0" class="-mx-1 my-1 h-px bg-border" />
    <ContextMenuSub v-if="item.children">
      <ContextMenuSubTrigger :class="[row, item.danger ? 'text-destructive' : '']" :disabled="item.disabled">
        <span class="flex-1">{{ item.label }}</span><ChevronRightIcon class="size-3.5" />
      </ContextMenuSubTrigger>
      <ContextMenuPortal>
        <ContextMenuSubContent :class="MENU_PANEL"><MenuItems :items="item.children" /></ContextMenuSubContent>
      </ContextMenuPortal>
    </ContextMenuSub>
    <ContextMenuItem
      v-else :class="[row, item.danger ? 'text-destructive' : '']" :disabled="item.disabled" @select="item.run?.()"
    >
      <span class="flex-1">{{ item.label }}</span><CheckIcon v-if="item.checked" class="size-3.5" />
      <span v-if="item.keys" class="text-xs text-muted-foreground">{{ item.keys }}</span>
    </ContextMenuItem>
  </template>
</template>
