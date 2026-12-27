<script setup lang="ts">
// Pourquoi le solveur refuse le montage tel que saisi, ou ne donne que du provisoire.
import ProvisionalLoads from "@/components/part-editor/ProvisionalLoads.vue";
import { useProjectContext } from "../context";

const { result, error } = useProjectContext().mount.editor.result;
</script>

<template>
  <p v-if="error" role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 p-2 text-xs text-destructive">
    {{ error }} Tant que c'est le cas, le projet garde la dernière version valable.
  </p>
  <ProvisionalLoads v-else :names="result?.toConfirm" :without-hardware="result?.withoutHardware" />
</template>
