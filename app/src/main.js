import { mount } from "svelte";
import "./theme.css";
import "./ui/strip.js";
import Shell from "./shell/Shell.svelte";

mount(Shell, { target: document.body });
