// Les panneaux de chaque côté du projet, ouverts ou non. Chaque vue garde les siens :
// la salle s'ouvre sans ses réglages, une grappe se monte avec.

import { useStorage } from "@vueuse/core";

export type Side = "left" | "right";
const panels = useStorage("panneaux", {
  room: { left: true, right: false },
  clusters: { left: true, right: true },
});
export const usePanels = () => panels;

export const viewOf = (path: string) => (path === "/project/clusters" ? "clusters" : "room");
