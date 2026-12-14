// Self-update from GitHub Releases through the Tauri updater plugin (signed `latest.json`).
// The plugin is loaded lazily and registered at runtime by the backend; if it is missing
// or not configured (for example a dev build without a signing key) we report "unavailable".

export type UpdateCheck =
  | { status: 'unavailable'; reason: string }
  | { status: 'up-to-date' }
  | { status: 'available'; version: string; notes: string | null; install: () => Promise<void> };

export async function checkForUpdate(): Promise<UpdateCheck> {
  try {
    const { check } = await import('@tauri-apps/plugin-updater');
    const update = await check();
    if (!update) return { status: 'up-to-date' };
    return {
      status: 'available',
      version: update.version,
      notes: update.body ?? null,
      install: async () => {
        await update.downloadAndInstall();
        const { relaunch } = await import('@tauri-apps/plugin-process');
        await relaunch();
      },
    };
  } catch (e) {
    return { status: 'unavailable', reason: e instanceof Error ? e.message : String(e) };
  }
}
