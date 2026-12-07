// Web preview: the real UI with the mock backend (src/lib/api/mock.ts), no Tauri needed.
import { mount } from "svelte";
import Preview from "./Preview.svelte";

mount(Preview, { target: document.getElementById("app")! });
