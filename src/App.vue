<script setup lang="ts">
import { computed } from "vue";
import { LibraryIcon, PanelLeftIcon, PanelRightIcon } from "@lucide/vue";
import { RouterLink, RouterView, useRoute } from "vue-router";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { TooltipProvider } from "@/components/ui/tooltip";
import { useAppMenu } from "@/composables/useAppMenu";
import { useActiveHistory, useHistoryShortcuts } from "@/composables/useHistory";
import { useLibrarySync } from "@/composables/useLibrarySync";
import { useLoadsFeed } from "@/composables/useLoadsProject";
import UnreadableNotice from "@/components/common/UnreadableNotice.vue";
import OnlineGllNotice from "@/components/common/OnlineGllNotice.vue";
import UpdateNotice from "@/components/common/UpdateNotice.vue";
import HistoryButtons from "@/components/common/HistoryButtons.vue";
import { Button } from "@/components/ui/button";
import { usePanels, viewOf } from "@/composables/usePanels";
import { api } from "@/lib/api";
import { PROJECT_VIEWS } from "@/router";

useHistoryShortcuts();
useAppMenu();
useLibrarySync();
if (getCurrentWebviewWindow().label === "main") useLoadsFeed();

const route = useRoute();
const history = useActiveHistory();
const panels = usePanels();
const shown = computed(() => panels.value[viewOf(route.path)]);
const modifier = navigator.userAgent.includes("Mac") ? "⌥⌘" : "Ctrl+Alt+";
</script>

<template>
  <TooltipProvider :delay-duration="150">
    <!-- `relative` : sans lui, un texte pour lecteur d'écran, en position absolue dans un
         panneau qui défile, allonge la page et toute la fenêtre se met à défiler. -->
    <div class="relative flex h-screen flex-col overflow-clip bg-background">
      <!-- Une fenêtre à part a son propre en-tête. -->
      <header v-if="!route.meta.standalone" class="flex shrink-0 items-center gap-3 border-b border-border bg-card px-2 py-1">
        <Button
          size="icon-sm" variant="ghost" aria-label="Panneau de gauche" :title="`Panneau de gauche (${modifier}G)`"
          :aria-pressed="shown.left" :class="shown.left ? 'text-primary' : 'text-muted-foreground'" @click="shown.left = !shown.left"
        >
          <PanelLeftIcon />
        </Button>
        <nav class="flex gap-1 text-sm" aria-label="Vues du projet">
          <RouterLink
            v-for="v in PROJECT_VIEWS" :key="v.path" :to="v.path" class="rounded-md px-3 py-1 hover:bg-accent hover:text-accent-foreground"
            :class="v.path === route.path ? 'bg-accent font-medium text-accent-foreground' : 'text-muted-foreground'"
          >
            {{ v.label }}
          </RouterLink>
        </nav>
        <HistoryButtons class="ml-auto" />
        <Button size="sm" variant="ghost" :class="{ 'ml-auto': !history }" @click="api.openLibrary('parts')"><LibraryIcon />Bibliothèque</Button>
        <Button
          size="icon-sm" variant="ghost" aria-label="Panneau de réglages" :title="`Panneau de réglages (${modifier}R)`"
          :aria-pressed="shown.right" :class="shown.right ? 'text-primary' : 'text-muted-foreground'" @click="shown.right = !shown.right"
        >
          <PanelRightIcon />
        </Button>
      </header>
      <UpdateNotice v-if="!route.meta.standalone" />
      <OnlineGllNotice v-if="!route.meta.standalone" />
      <UnreadableNotice v-if="!route.meta.standalone" />
      <main class="min-h-0 flex-1">
        <RouterView />
      </main>
    </div>
  </TooltipProvider>
</template>
