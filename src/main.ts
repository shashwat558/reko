import { mount } from "svelte";
import "@fontsource-variable/inter";
import "./app.css";
import App from "./App.svelte";

const route = location.hash.replace(/^#\/?/, "") || "main";
document.documentElement.dataset.window = route;

export default mount(App, { target: document.getElementById("app")!, props: { route } });
