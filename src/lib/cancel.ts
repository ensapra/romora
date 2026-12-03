import { api } from "./api";

export function cancel(id: string) {
  return api.cancelDownload(id);
}
