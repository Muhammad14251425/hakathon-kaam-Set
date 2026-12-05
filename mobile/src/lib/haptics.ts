import * as Haptics from 'expo-haptics';

/**
 * Haptics are a nice-to-have. Some runtimes (e.g. certain Expo Go builds) don't include every
 * haptics method and throw "not available on android". Never let that break the app:
 * swallow both sync throws and rejected promises.
 */
function safe(fn: () => Promise<void>) {
  try {
    fn().catch(() => undefined);
  } catch {
    // not available on this device/runtime
  }
}

export const tap = () => safe(() => Haptics.selectionAsync());
export const impact = () => safe(() => Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Medium));
export const success = () =>
  safe(() => Haptics.notificationAsync(Haptics.NotificationFeedbackType.Success));
