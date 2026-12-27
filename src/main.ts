import "./lib/styles/app.css";
import { mount } from "svelte";
import App from "./App.svelte";
import { language } from "./lib/i18n";
import { watchImages } from "./lib/images";
import { theme } from "./lib/state/theme.svelte";

document.documentElement.lang = language;
watchImages();
theme.start();

export default mount(App, { target: document.getElementById("app")! });
