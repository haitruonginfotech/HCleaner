import { useEffect, useState } from 'react';
import { api } from './api';
import { matchInstalled } from './apps';

/** Icons (base64 PNG) for program names, found by matching them to installed programs. */
export function useProgramIcons(names: string[]): Record<string, string> {
  const [icons, setIcons] = useState<Record<string, string>>({});
  const key = names.join('\n');
  useEffect(() => {
    if (!key) return;
    let live = true;
    void (async () => {
      try {
        const apps = await api.installedApps();
        const byName = new Map<string, string>();
        for (const n of key.split('\n')) {
          const hit = matchInstalled(n, apps);
          if (hit) byName.set(n, hit.id);
        }
        const ids = [...new Set(byName.values())].slice(0, 64);
        const got = await api.appIcons(ids);
        const byId = new Map(got.map((g) => [g.id, g.pngBase64]));
        const out: Record<string, string> = {};
        for (const [n, id] of byName) {
          const png = byId.get(id);
          if (png) out[n] = png;
        }
        if (live) setIcons(out);
      } catch {
        /* icons are optional */
      }
    })();
    return () => {
      live = false;
    };
  }, [key]);
  return icons;
}
