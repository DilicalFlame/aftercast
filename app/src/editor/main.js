import { mount } from "svelte";
import "../theme.css";
import "./app.css";
import "./canvas.css";
import App from "./App.svelte";

mount(App, { target: document.body });
