<script setup lang="ts">
import { useId } from "vue";
import { Button } from "@/components/ui/button";
import InfoTip from "@/components/ui/info-tip/InfoTip.vue";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

/** `tagged` : la pièce porte des étiquettes ; `branded` : une marque. */
const { part, tagged } = defineProps<{ part: { name: string; brand?: string; tags?: string[]; toConfirm?: boolean }; tagged?: boolean; branded?: boolean }>();
const id = useId();
function setTags(e: Event) {
  const tags = (e.target as HTMLInputElement).value.split(",").map((t) => t.trim()).filter(Boolean);
  part.tags = [...new Set(tags)];
}
</script>

<template>
  <div v-if="part.toConfirm" class="flex flex-col items-start gap-2 rounded-lg border border-status-warn/50 bg-status-warn/10 p-2.5 text-xs">
    <p>
      Cotes de départ : le logiciel les a proposées pour que la pièce se monte. Remplace-les par celles de tes plans.
      D'ici là, toute charge calculée avec elle est signalée comme provisoire.
    </p>
    <Button size="xs" variant="outline" @click="part.toConfirm = false">J'ai relu toutes les cotes</Button>
  </div>
  <div class="flex flex-col gap-1">
    <Label :for="`${id}-name`" class="text-xs text-muted-foreground">Nom</Label>
    <Input :id="`${id}-name`" v-model="part.name" />
  </div>
  <div v-if="branded" class="flex flex-col gap-1">
    <Label :for="`${id}-brand`" class="text-xs text-muted-foreground">Marque</Label>
    <Input :id="`${id}-brand`" :model-value="part.brand ?? ''" placeholder="Sans marque" @change="part.brand = ($event.target as HTMLInputElement).value.trim()" />
  </div>
  <div v-if="tagged" class="flex flex-col gap-1">
    <Label :for="`${id}-tags`" class="flex items-center gap-0 text-xs text-muted-foreground">
      Étiquettes<InfoTip text="Pour chercher et ranger, comme un nom de gamme. Sépare-les par une virgule. Elles ne disent pas ce qui se monte avec quoi." />
    </Label>
    <Input :id="`${id}-tags`" :model-value="(part.tags ?? []).join(', ')" placeholder="Aucune" @change="setTags" />
  </div>
</template>
