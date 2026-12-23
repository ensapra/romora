// Settings opens from anywhere: the header, the controller's menu button, or a notice that says
// what has to be put right there.
export const settingsWindow = $state({ open: false, page: undefined as string | undefined });

/** Opens Settings, on one of its pages when given. */
export function openSettings(page?: string) {
  settingsWindow.page = page;
  settingsWindow.open = true;
}
