<script setup lang="ts">
// La bibliothèque dans sa fenêtre, ouverte par `src-tauri/src/tools.rs` qui dit quoi montrer.
// Le matériel, les targets, les matériaux et les sons n'ont rien en commun : chacun a son onglet.
import { defineAsyncComponent, nextTick, onMounted, onScopeDispose, ref } from "vue";
import { BrickWallIcon, MusicIcon, SlidersVerticalIcon, SpeakerIcon } from "@lucide/vue";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import UnreadableNotice from "@/components/common/UnreadableNotice.vue";
import HistoryButtons from "@/components/common/HistoryButtons.vue";
import { api } from "@/lib/api";
import LibraryBrowser from "./LibraryBrowser.vue";

const TargetLibrary = defineAsyncComponent(() => import("@/components/targets/TargetLibrary.vue"));
const MaterialLibrary = defineAsyncComponent(() => import("@/components/materials/MaterialLibrary.vue"));
const SoundLibrary = defineAsyncComponent(() => import("./SoundLibrary.vue"));
const TABS = [
  { value: "parts", label: "Matériel", icon: SpeakerIcon },
  { value: "targets", label: "Targets", icon: SlidersVerticalIcon },
  { value: "materials", label: "Matériaux", icon: BrickWallIcon },
  { value: "sounds", label: "Sons", icon: MusicIcon },
] as const;

const props = defineProps<{ part?: string }>();
const browser = ref<InstanceType<typeof LibraryBrowser>>();
const tab = ref<(typeof TABS)[number]["value"]>("parts");

async function step(by: number) {
  const at = TABS.findIndex((t) => t.value === tab.value);
  tab.value = TABS[(at + by + TABS.length) % TABS.length].value;
  await nextTick();
  document.getElementById(`library-${tab.value}`)?.focus();
}

async function show(part: string) {
  tab.value = part === "targets" || part === "materials" || part === "sounds" ? part : "parts";
  if (part === "import") return browser.value?.pick();
  if (part === "online") return browser.value?.showOnline(true);
  if (part !== "asked") return;
  // Le fichier double-cliqué dans le système.
  const path = await api.takeAskedParts();
  if (path) browser.value?.receive(path);
}

const heard = getCurrentWebviewWindow().listen<string>("library-show", (e) => void show(e.payload));
onScopeDispose(() => void heard.then((stop) => stop()));
onMounted(() => void show(props.part || "parts"));
</script>

<template>
  <div class="flex h-full flex-col">
    <header class="flex h-12 shrink-0 items-center border-b border-border bg-card px-3">
      <div role="tablist" aria-label="Bibliothèque" class="flex gap-1 text-sm" @keydown.left.prevent="step(-1)" @keydown.right.prevent="step(1)">
        <button
          v-for="t in TABS" :id="`library-${t.value}`" :key="t.value" type="button" role="tab"
          class="flex items-center gap-2 rounded-md px-3 py-1.5 hover:bg-accent hover:text-accent-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
          :class="tab === t.value ? 'bg-accent font-medium text-accent-foreground' : 'text-muted-foreground'"
          :aria-selected="tab === t.value" :tabindex="tab === t.value ? 0 : -1" aria-controls="library-panel" @click="tab = t.value"
        >
          <component :is="t.icon" class="size-4" />{{ t.label }}
        </button>
      </div>
      <HistoryButtons class="ml-auto" />
    </header>
    <UnreadableNotice />
    <div id="library-panel" role="tabpanel" :aria-labelledby="`library-${tab}`" class="min-h-0 flex-1">
      <!-- Gardé en place : on y retrouve sa marque et sa pièce. -->
      <LibraryBrowser v-show="tab === 'parts'" ref="browser" class="h-full" />
      <TargetLibrary v-if="tab === 'targets'" />
      <MaterialLibrary v-else-if="tab === 'materials'" />
      <SoundLibrary v-else-if="tab === 'sounds'" />
    </div>
  </div>
</template>
