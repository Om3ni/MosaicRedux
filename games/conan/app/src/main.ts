// The Conan window: Conan's theme over the shared look, then the window itself.
import "./theme.css.ts";
import "@mosaic/ui/theme/base.css.ts";

import { mount } from "svelte";

import App from "./App.svelte";

const target = document.getElementById("app");
if (!target) throw new Error("index.html has no #app to mount the window in");
mount(App, { target });
