// Web preview: the real UI with the mock backend (src/lib/mock.ts), no Tauri needed.
import { mount } from "svelte";
import "../src/app.css";
import Page from "../src/routes/+page.svelte";

mount(Page, { target: document.getElementById("app")! });
