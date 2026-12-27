import { createRouter, createWebHashHistory, type RouteRecordRaw } from "vue-router";

const projectView = () => import("@/components/project/ProjectView.vue");

/** Les vues du projet, une seule page : passer de l'une à l'autre garde le projet ouvert. */
export const PROJECT_VIEWS = [
  { path: "/project", label: "Salle" },
  { path: "/project/clusters", label: "Grappes et stacks" },
];

// Tout est chargé à la demande : la 3D n'a pas à peser sur les autres fenêtres.
export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    ...PROJECT_VIEWS.map((v): RouteRecordRaw => ({ path: v.path, component: projectView })),
    // Un éditeur par fenêtre, sans la navigation de l'application.
    ...Object.entries({
      speaker: () => import("@/components/speaker-editor/SpeakerEditor.vue"),
      bumper: () => import("@/components/rigging-editor/BumperEditor.vue"),
      bar: () => import("@/components/rigging-editor/BarEditor.vue"),
    }).map(([page, component]): RouteRecordRaw => ({
      path: `/${page}/:id`, component, props: true, meta: { standalone: true },
    })),
    // Le menu Outils, une fenêtre par outil (`src-tauri/src/tools.rs`).
    { path: "/library/:part?", component: () => import("@/components/library/LibraryWindow.vue"), props: true, meta: { standalone: true } },
    { path: "/loads", component: () => import("@/components/aggregate/LoadsWindow.vue"), meta: { standalone: true } },
    { path: "/wst", component: () => import("@/components/toolbox/wst/WstCalculator.vue"), meta: { standalone: true } },
    { path: "/:other(.*)*", redirect: PROJECT_VIEWS[0].path },
  ],
});
