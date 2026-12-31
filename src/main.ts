import { createApp } from "vue";
import "./styles.css";
import App from "./App.vue";
import { applyFontSize, applyTheme, store } from "./store";

applyTheme(store.theme || "default");
applyFontSize(store.fontSize || "14");
createApp(App).mount("#app");
