import * as Location from 'expo-location';
import { useCallback, useEffect, useState } from 'react';

export type Coords = { lat: number; lng: number };
export type PermState = 'unknown' | 'granted' | 'denied';

/** Karachi, Gulshan-e-Iqbal — used as the map's starting point before GPS arrives. */
export const KARACHI: Coords = { lat: 24.92, lng: 67.09 };

export async function areaNameFor(c: Coords): Promise<string | null> {
  try {
    const [r] = await Location.reverseGeocodeAsync({ latitude: c.lat, longitude: c.lng });
    if (!r) return null;
    const parts = [r.district ?? r.subregion, r.street ?? r.name].filter(Boolean);
    return parts.length ? parts.join(', ') : (r.city ?? null);
  } catch {
    return null;
  }
}

export async function addressFor(c: Coords): Promise<string | null> {
  try {
    const [r] = await Location.reverseGeocodeAsync({ latitude: c.lat, longitude: c.lng });
    return (
      r?.formattedAddress ?? ([r?.name, r?.street, r?.district].filter(Boolean).join(', ') || null)
    );
  } catch {
    return null;
  }
}

/** Asks for foreground location once and returns the current position plus a reverse-geocoded area name. */
export function useCurrentLocation(auto = true) {
  const [perm, setPerm] = useState<PermState>('unknown');
  const [coords, setCoords] = useState<Coords | null>(null);
  const [area, setArea] = useState<string | null>(null);
  const [address, setAddress] = useState<string | null>(null);
  const [loading, setLoading] = useState(auto);

  const locate = useCallback(async () => {
    try {
      // First state change happens after an await, so this is safe to start from an effect.
      const { status } = await Location.requestForegroundPermissionsAsync();
      setLoading(true);
      if (status !== 'granted') {
        setPerm('denied');
        return null;
      }
      setPerm('granted');
      const last = await Location.getLastKnownPositionAsync();
      if (last) setCoords({ lat: last.coords.latitude, lng: last.coords.longitude });
      const pos = await Location.getCurrentPositionAsync({ accuracy: Location.Accuracy.Balanced });
      const c = { lat: pos.coords.latitude, lng: pos.coords.longitude };
      setCoords(c);
      const [a, addr] = await Promise.all([areaNameFor(c), addressFor(c)]);
      setArea(a);
      setAddress(addr);
      return c;
    } catch {
      return null;
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!auto) return;
    const id = setTimeout(() => void locate(), 0);
    return () => clearTimeout(id);
  }, [auto, locate]);

  return { perm, coords, area, address, loading, locate, setCoords, setArea, setAddress };
}
