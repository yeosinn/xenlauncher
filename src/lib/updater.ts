import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

export interface LauncherUpdateInfo {
  version: string;
  currentVersion: string;
  date?: string;
  body?: string;
  install: (onProgress: (pct: number | null) => void) => Promise<void>;
  dispose: () => Promise<void>;
}

function wrapUpdate(update: Update): LauncherUpdateInfo {
  return {
    version: update.version,
    currentVersion: update.currentVersion,
    date: update.date,
    body: update.body,
    install: async (onProgress) => {
      let total = 0;
      let downloaded = 0;
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          total = event.data.contentLength ?? 0;
          downloaded = 0;
          onProgress(total > 0 ? 0 : null);
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          if (total > 0) {
            onProgress(Math.min(100, Math.round((downloaded / total) * 100)));
          }
        } else if (event.event === "Finished") {
          onProgress(100);
        }
      });
      await relaunch();
    },
    dispose: async () => {
      await update.close().catch(() => {});
    },
  };
}

export async function getInstalledVersion(): Promise<string> {
  try {
    return await getVersion();
  } catch {
    return "0.1.0";
  }
}

export async function checkForUpdateStrict(): Promise<LauncherUpdateInfo | null> {
  const update = await check({ timeout: 10_000 });
  return update ? wrapUpdate(update) : null;
}

export async function checkForUpdateSafe(): Promise<LauncherUpdateInfo | null> {
  try {
    return await checkForUpdateStrict();
  } catch {
    return null;
  }
}
