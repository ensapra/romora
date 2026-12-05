<script lang="ts">
  import "../app.css";
  import { logUncaughtErrors } from "$lib/errorLog";
  import { platformInfo } from "$lib/api";
  import { initializePlatform } from "$lib/platform.svelte";
  logUncaughtErrors();
  void initializePlatform(platformInfo);
  let { children } = $props();
</script>

{@render children()}
