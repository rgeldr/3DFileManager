/**
 * Reload the webview the same way native Refresh and Ctrl+R do.
 * In-memory UI state resets; persisted settings come back on startup.
 */
export function reloadAppView(): void {
  window.location.reload();
}