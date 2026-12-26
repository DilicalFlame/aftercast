import { mount } from "svelte";
import "../theme.css";
import "./app.css";
import "./canvas.css";
import "../ui/strip.js";
import App from "./App.svelte";

mount(App, { target: document.body });
