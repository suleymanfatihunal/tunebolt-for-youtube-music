import "./lib/styles/app.css";
import { mount } from "svelte";
import App from "./App.svelte";
import { watchImages } from "./lib/images";

watchImages();

export default mount(App, { target: document.getElementById("app")! });
