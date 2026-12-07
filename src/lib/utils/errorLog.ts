// Sends uncaught interface errors to Romora's log file, so bug reports include them.
import { api, inApp } from "$lib/api/api";

let installed = false;

export function logUncaughtErrors() {
  if (installed || !inApp || typeof window === "undefined") return;
  installed = true;
  window.addEventListener("error", (e) => {
    const where = e.filename ? ` (${e.filename.split("/").pop()}:${e.lineno})` : "";
    void api.log("error", `${e.message}${where}`).catch(() => {});
  });
  window.addEventListener("unhandledrejection", (e) => {
    const r = e.reason;
    void api.log("error", `Unhandled: ${r instanceof Error ? (r.stack ?? r.message) : String(r)}`).catch(() => {});
  });
}
