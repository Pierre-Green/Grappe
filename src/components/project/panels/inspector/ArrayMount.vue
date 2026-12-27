<script setup lang="ts">
// Le montage : enceintes, angles, bumper et accroche.
import { computed } from "vue";
import FrameExport from "@/components/cluster-editor/panels/FrameExport.vue";
import GeneralFields from "@/components/cluster-editor/panels/GeneralFields.vue";
import RiggingPanel from "@/components/cluster-editor/panels/RiggingPanel.vue";
import SpeakerChain from "@/components/cluster-editor/panels/SpeakerChain.vue";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { useProjectContext } from "../../context";
import MountError from "../MountError.vue";

const { mount } = useProjectContext();
const { cluster, sharedWith } = mount;
const others = computed(() => sharedWith.value.map((a) => a.name).join(", "));
</script>

<template>
  <p v-if="!cluster" class="text-xs text-destructive">
    Ce montage n'est plus dans le projet : choisis-en un autre dans « Placement ».
  </p>
  <template v-else>
    <div v-if="sharedWith.length > 0" class="flex items-center justify-between gap-2 rounded-md bg-muted/50 p-2.5 text-xs">
      <span>Vaut aussi pour {{ others }}.</span>
      <Button size="xs" variant="outline" @click="mount.separate">Séparer</Button>
    </div>
    <MountError />
    <SpeakerChain />
    <Separator />
    <GeneralFields placed />
    <RiggingPanel />
    <FrameExport />
  </template>
</template>
