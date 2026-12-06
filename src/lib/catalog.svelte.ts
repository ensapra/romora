// The Store's catalog entries, loaded once by the shell and shared, so any list of ports or
// emulators can show the same pictures as the Store.
import type { StoreItem } from "./api";

export const catalog = $state({ items: [] as StoreItem[] });

export const catalogItem = (id: string): StoreItem | undefined => catalog.items.find((i) => i.id === id);
