<script lang="ts">
  import "../app.css";
  import { logUncaughtErrors } from "$lib/errorLog";
  logUncaughtErrors();
  let { children } = $props();
</script>

{@render children()}
