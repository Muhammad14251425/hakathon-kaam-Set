import * as Location from 'expo-location';
import { useEffect } from 'react';
import { AppState } from 'react-native';

import { sendWorkerLocation } from '@/api/hooks';

/**
 * While `active`, sends the worker's location every `intervalMs` (and once right away,
 * and whenever the app returns to the foreground). Used as the online heartbeat (45 s)
 * and as live tracking during an accepted job (15 s).
 */
export function useLocationHeartbeat(active: boolean, intervalMs: number) {
  useEffect(() => {
    if (!active) return;
    let stopped = false;

    const beat = async () => {
      try {
        const perm = await Location.getForegroundPermissionsAsync();
        if (!perm.granted || stopped) return;
        const pos = await Location.getCurrentPositionAsync({
          accuracy: Location.Accuracy.Balanced,
        });
        if (!stopped) await sendWorkerLocation(pos.coords.latitude, pos.coords.longitude);
      } catch {
        // next beat will retry
      }
    };

    void beat();
    const id = setInterval(() => void beat(), intervalMs);
    const sub = AppState.addEventListener('change', (s) => s === 'active' && void beat());
    return () => {
      stopped = true;
      clearInterval(id);
      sub.remove();
    };
  }, [active, intervalMs]);
}
