<script setup lang="ts">
// L'éditeur d'enceinte, dans sa propre fenêtre. Deux onglets : l'objet physique, et ce
// qu'il rayonne. Chacun a sa liste à gauche, l'élément choisi à droite et ses calques
// dans la même 3D ; les courbes et l'assistant de mesure sont à l'acoustique.
import { computed, ref, shallowRef, watch } from "vue";
import PartHeader from "@/components/part-editor/PartHeader.vue";
import { Button } from "@/components/ui/button";
import type { Point3 } from "@/lib/types";
import { VIEW_PRESETS } from "@/lib/Viewport";
import AcousticTree from "./panels/AcousticTree.vue";
import BalloonStart from "./panels/BalloonStart.vue";
import BalloonPanel from "./panels/BalloonPanel.vue";
import CaptureDock from "./capture/CaptureDock.vue";
import CapturePanel from "./capture/CapturePanel.vue";
import { useCapture } from "./capture/useCapture";
import { provideSpeakerEditor } from "./context";
import AcousticDock from "./panels/AcousticDock.vue";
import DeclaredAcoustics from "./panels/DeclaredAcoustics.vue";
import EditorTabs from "./panels/EditorTabs.vue";
import FitPanel from "./panels/FitPanel.vue";
import HardwarePanel from "./panels/HardwarePanel.vue";
import ImportDialog from "./panels/ImportDialog.vue";
import MeshPanel from "./panels/MeshPanel.vue";
import OriginPanel from "./panels/OriginPanel.vue";
import PhysicalTree from "./panels/PhysicalTree.vue";
import SetPanel from "./panels/SetPanel.vue";
import SheetPanel from "./panels/SheetPanel.vue";
import { useAcoustics } from "./useAcoustics";
import { useSpeakerDocument } from "./useSpeakerDocument";
import SpeakerCanvas from "./viewer/SpeakerCanvas.vue";

const props = defineProps<{ id: string }>();
const document = useSpeakerDocument(props.id);
const acoustics = useAcoustics(document);
const capture = useCapture(document);
provideSpeakerEditor({ document, acoustics, capture });
const { view, tab, chosen, selection, status, error } = document;
const measuring = computed(() => tab.value === "acoustic" && capture.active.value);

const canvas = ref<InstanceType<typeof SpeakerCanvas>>();
const starter = ref<InstanceType<typeof BalloonStart>>();
const importer = ref<InstanceType<typeof ImportDialog>>();
// Choisir un autre élément acoustique ou importer un dossier, c'est quitter l'assistant ;
// aller vérifier une cote dans l'onglet physique, non.
watch(() => chosen.acoustic, () => capture.active.value && !capture.running.value && void capture.close());
const model = shallowRef<{ size: Point3; center: Point3 } | null>(null);
</script>

<template>
  <div class="flex h-full flex-col">
    <PartHeader :name="view?.name ?? 'Enceinte'" :status="status" :readonly="document.readonly.value" @duplicate="document.duplicate">
      <EditorTabs v-if="view" />
      <span v-if="importer?.busy === 'reading'" class="text-xs text-muted-foreground">Lecture des mesures…</span>
      <template #actions>
        <Button v-for="v in VIEW_PRESETS" :key="v.preset" size="sm" variant="ghost" @click="canvas?.setView(v.preset)">{{ v.label }}</Button>
      </template>
    </PartHeader>
    <div id="speaker-editor-panel" class="flex min-h-0 flex-1" role="tabpanel" :aria-labelledby="`speaker-editor-${tab}`">
      <aside class="w-64 shrink-0 overflow-y-auto border-r border-border bg-card p-3">
        <PhysicalTree v-if="tab === 'physical'" />
        <AcousticTree v-else @import="importer?.start($event)" @start="starter?.start()" />
      </aside>
      <div class="flex min-w-0 flex-1 flex-col">
        <div class="relative min-h-0 flex-1">
          <SpeakerCanvas ref="canvas" @model="model = $event" />
          <p v-if="error" role="alert" class="absolute top-3 right-3 max-w-sm rounded-lg border border-destructive/40 bg-card p-2.5 text-xs text-destructive">
            {{ error }}
          </p>
        </div>
        <CaptureDock v-if="measuring" />
        <AcousticDock v-else-if="tab === 'acoustic'" />
      </div>
      <aside class="shrink-0 overflow-y-auto border-l border-border bg-card p-4" :class="measuring ? 'w-96' : 'w-80'">
        <CapturePanel v-if="measuring" @folder="importer?.start(true)" />
        <MeshPanel v-else-if="selection.kind === 'mesh'" :box="model" />
        <BalloonPanel v-else-if="selection.kind === 'balloons'" @start="starter?.start()" />
        <OriginPanel v-else-if="selection.kind === 'origin'" :key="selection.id" />
        <SetPanel v-else-if="selection.kind === 'set'" :key="selection.id" />
        <HardwarePanel v-else-if="selection.kind === 'hardware' || selection.kind === 'rigging'" />
        <FitPanel v-else-if="selection.kind === 'fit'" />
        <DeclaredAcoustics v-else-if="selection.kind === 'acoustics'" />
        <SheetPanel v-else />
      </aside>
    </div>
    <ImportDialog ref="importer" />
    <BalloonStart ref="starter" @folder="importer?.start(true)" />
  </div>
</template>
