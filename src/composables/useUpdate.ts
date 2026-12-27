// Les mises à jour de l'application, dans la fenêtre principale. Rust cherche, télécharge et
// installe ; rien ne part sans un clic, et tout s'enregistre avant de relancer.

import { computed, ref } from "vue";
import { listen } from "@tauri-apps/api/event";
import { api } from "@/lib/api";
import type { Release } from "@/lib/types";
import { saveAll } from "./useAutosave";

type Step = "idle" | "checking" | "current" | "available" | "downloading" | "installing";

const step = ref<Step>("idle");
const release = ref<Release | null>(null);
const progress = ref(0);
const error = ref<string | null>(null);
const busy = computed(() => ["checking", "downloading", "installing"].includes(step.value));

/** `asked` : par le menu. Au lancement, être à jour ou hors ligne ne se dit pas. */
async function check(asked = false) {
  if (busy.value) return;
  error.value = null;
  step.value = asked ? "checking" : "idle";
  try {
    release.value = await api.checkUpdate();
    step.value = release.value ? "available" : asked ? "current" : "idle";
  } catch (e) {
    step.value = "idle";
    if (asked) error.value = String(e);
    else console.warn("mise à jour :", e);
  }
}

async function install() {
  if (busy.value) return;
  error.value = null;
  progress.value = 0;
  step.value = "downloading";
  const heard = listen<number>("update-progress", ({ payload }) => (progress.value = payload));
  try {
    await api.downloadUpdate();
    step.value = "installing";
    await saveAll();
    await api.installUpdate();
  } catch (e) {
    step.value = "available";
    error.value = e instanceof Error ? e.message : String(e);
  } finally {
    void heard.then((stop) => stop());
  }
}

function dismiss() {
  step.value = "idle";
  error.value = null;
}

export const useUpdate = () => ({ step, release, progress, error, busy, check, install, dismiss });
