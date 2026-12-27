<script setup lang="ts">
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { useProjectContext } from "../context";

const shown = defineModel<boolean>("open", { required: true });
const { project } = useProjectContext();
const { scene } = project;

function confirm() {
  shown.value = false;
  void project.remove();
}
</script>

<template>
  <Dialog v-model:open="shown">
    <DialogContent class="sm:max-w-md">
      <DialogHeader>
        <DialogTitle>Supprimer « {{ scene?.name }} » ?</DialogTitle>
        <DialogDescription>
          La salle, les grappes, leur placement et les réglages du projet seront perdus. Tes pièces restent dans la bibliothèque.
        </DialogDescription>
      </DialogHeader>
      <div class="flex justify-end gap-2">
        <Button variant="outline" @click="shown = false">Annuler</Button>
        <Button variant="destructive" @click="confirm">Supprimer définitivement</Button>
      </div>
    </DialogContent>
  </Dialog>
</template>
