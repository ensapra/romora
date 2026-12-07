import type { SourceFieldInfo, SourceInfo } from "$lib/api/api";

export function sourceFieldsValid(fields: SourceFieldInfo[], values: Record<string, string>): boolean {
  return fields.every((field) => {
    if (!field.required) return true;
    const value = values[field.id] ?? "";
    return field.kind === "password" ? value.length > 0 : !!value.trim();
  });
}

export function moveItem<T>(items: T[], index: number, delta: -1 | 1): T[] {
  const target = index + delta;
  if (index < 0 || index >= items.length || target < 0 || target >= items.length) return items;
  const next = [...items];
  [next[index], next[target]] = [next[target], next[index]];
  return next;
}

export function sourceLocation(source: SourceInfo): string {
  return source.kind === "folder" ? source.path ?? "Folder path unavailable" : source.url ?? "RomM address unavailable";
}
