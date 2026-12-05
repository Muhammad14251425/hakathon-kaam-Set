import * as Location from 'expo-location';
import { useCallback, useEffect, useRef, useState } from 'react';

export type Coords = { lat: number; lng: number };
export type PermState = 'unknown' | 'granted' | 'denied';

/** Karachi, Gulshan-e-Iqbal — used as the map's starting point before GPS arrives. */
export const KARACHI: Coords = { lat: 24.92, lng: 67.09 };

export type Place = { area: string | null; address: string | null };

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function withTimeout<T>(p: Promise<T>, ms: number): Promise<T | null> {
  return Promise.race([p, sleep(ms).then(() => null)]);
}

/**
 * Coordinates → area name + full address, with ONE geocoder call per attempt.
 * Android's geocoder is a network service that often fails or returns nothing for a moment,
 * so retry a few times with a short backoff instead of silently giving up.
 */
export async function placeFor(c: Coords, attempts = 3): Promise<Place> {
  for (let i = 0; i < attempts; i++) {
    try {
      const res = await withTimeout(
        Location.reverseGeocodeAsync({ latitude: c.lat, longitude: c.lng }),
        8000,
      );
      const r = res?.[0];
      if (r) {
        const parts = [r.district ?? r.subregion, r.street ?? r.name].filter(Boolean);
        const area = parts.length ? parts.join(', ') : (r.city ?? null);
        const address =
          r.formattedAddress ?? ([r.name, r.street, r.district].filter(Boolean).join(', ') || null);
        if (area || address) return { area, address };
      }
    } catch {
      // try again
    }
    if (i < attempts - 1) await sleep(800 * (i + 1));
  }
  return { area: null, address: null };
}

export async function areaNameFor(c: Coords): Promise<string | null> {
  return (await placeFor(c)).area;
}

/** Asks for foreground location and returns the position plus a reverse-geocoded area and address. */
export function useCurrentLocation(auto = true) {
  const [perm, setPerm] = useState<PermState>('unknown');
  const [coords, setCoords] = useState<Coords | null>(null);
  const [area, setArea] = useState<string | null>(null);
  const [address, setAddress] = useState<string | null>(null);
  const [loading, setLoading] = useState(auto);
  const run = useRef(0);

  const locate = useCallback(async () => {
    const id = ++run.current;
    const live = () => id === run.current;
    try {
      // First state change happens after an await, so this is safe to start from an effect.
      const { status } = await Location.requestForegroundPermissionsAsync();
      if (!live()) return null;
      setLoading(true);
      if (status !== 'granted') {
        setPerm('denied');
        return null;
      }
      setPerm('granted');

      const apply = async (c: Coords) => {
        setCoords(c);
        const place = await placeFor(c);
        if (!live()) return false;
        if (place.area) setArea(place.area);
        if (place.address) setAddress(place.address);
        return !!place.area;
      };

      // Fast path: the last known position usually exists and is close enough for an area name.
      const last = await Location.getLastKnownPositionAsync().catch(() => null);
      let best: Coords | null = last
        ? { lat: last.coords.latitude, lng: last.coords.longitude }
        : null;
      if (best) await apply(best);

      // Fresh fix, but never wait forever (GPS indoors / location services slow).
      const pos = await withTimeout(
        Location.getCurrentPositionAsync({ accuracy: Location.Accuracy.Balanced }),
        12000,
      ).catch(() => null);
      if (pos && live()) {
        best = { lat: pos.coords.latitude, lng: pos.coords.longitude };
        await apply(best);
      }
      return best;
    } catch {
      return null;
    } finally {
      if (live()) setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!auto) return;
    const id = setTimeout(() => void locate(), 0);
    return () => clearTimeout(id);
  }, [auto, locate]);

  return { perm, coords, area, address, loading, locate, setCoords, setArea, setAddress };
}
