import { createApp } from "vue";
import { createPinia } from "pinia";
import VueKonva from "vue-konva";
import App from "./App.vue";
import { APP_NAME } from "./lib/app";
import { router } from "./router";
import { syncThemeWithSystem } from "./lib/theme";
import "./style.css";

document.title = APP_NAME;
// Appliqué avant le mount pour éviter un flash du mauvais thème au démarrage.
syncThemeWithSystem();

// Chargés à la demande : la version livrée ne les contient pas.
if (import.meta.env.DEV) {
  const { devtools } = await import("@vue/devtools");
  devtools.connect(/* host (the default is "http://localhost"), port (the default is 8090) */)
}

const app = createApp(App);

// vue-konva's generic shape components (Group, Circle, ...) render a bare
// child list with no single DOM root, so Vue's dev-only "extraneous listener"
// heuristic fires whenever we bind @click/@mouseenter/@mouseleave on them —
// even though vue-konva actually wires those listeners itself by reading
// vnode.props and calling Konva's own .on(), independently of that heuristic.
// Harmless and dev-only (stripped in production); just noisy, so filter it.
app.config.warnHandler = (msg, _instance, trace) => {
  if (msg.includes("Extraneous non-emits event listeners")) return;
  console.warn(`[Vue warn]: ${msg}${trace}`);
};

// Un canvas ne se redessine pas quand la police arrive : les étiquettes des vues 3D
// garderaient celle de secours. Elle est dans l'application, l'attente est brève.
await document.fonts.load("600 28px 'Geist Variable'", "A").catch(console.warn);

app.use(createPinia()).use(router).use(VueKonva).mount("#app");
