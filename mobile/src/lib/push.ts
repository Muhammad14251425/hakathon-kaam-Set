import { isRunningInExpoGo } from 'expo';
import Constants from 'expo-constants';
import * as Device from 'expo-device';
import * as Notifications from 'expo-notifications';
import { AndroidImportance } from 'expo-notifications';
import { router } from 'expo-router';
import { useEffect } from 'react';
import { Platform } from 'react-native';

import { registerPushToken } from '@/api/hooks';
import type { Role } from '@/api/types';
import { useAuth } from '@/store/auth';

Notifications.setNotificationHandler({
  handleNotification: async () => ({
    shouldShowBanner: true,
    shouldShowList: true,
    shouldPlaySound: true,
    shouldSetBadge: false,
  }),
});

export type PushPermission = 'granted' | 'denied' | 'undetermined';

/**
 * Remote push isn't available in Expo Go on Android (SDK 53+); there the app relies on the
 * WebSocket for live updates. A development build gets real push.
 */
export const pushSupported = !(isRunningInExpoGo() && Platform.OS === 'android');

async function getToken(): Promise<string | null> {
  if (!Device.isDevice || !pushSupported) return null;
  if (Platform.OS === 'android') {
    await Notifications.setNotificationChannelAsync('default', {
      name: 'Jobs and offers',
      importance: AndroidImportance.HIGH,
      lightColor: '#F25C05',
    });
  }
  const projectId =
    Constants.expoConfig?.extra?.eas?.projectId ?? Constants.easConfig?.projectId ?? undefined;
  try {
    const { data } = await Notifications.getExpoPushTokenAsync(projectId ? { projectId } : {});
    return data;
  } catch {
    // No EAS project id in a local dev build: push is unavailable, realtime still works.
    return null;
  }
}

export async function ensurePushPermission(): Promise<PushPermission> {
  const current = await Notifications.getPermissionsAsync();
  if (current.granted) return 'granted';
  if (!current.canAskAgain) return 'denied';
  const asked = await Notifications.requestPermissionsAsync();
  return asked.granted ? 'granted' : asked.canAskAgain ? 'undetermined' : 'denied';
}

/** Registers this device's Expo push token for the active role. */
export function usePushRegistration(role: Role | null) {
  const token = useAuth((s) => s.accessToken);
  useEffect(() => {
    if (!role || !token || !pushSupported) return;
    let cancelled = false;
    void (async () => {
      if ((await ensurePushPermission()) !== 'granted') return;
      const pushToken = await getToken();
      if (pushToken && !cancelled) await registerPushToken(role, pushToken).catch(() => undefined);
    })();
    return () => {
      cancelled = true;
    };
  }, [role, token]);
}

type PushData = { request_id?: string; type?: string };

/** Opens the right screen when a notification is tapped. */
export function useNotificationRouting() {
  useEffect(() => {
    const sub = Notifications.addNotificationResponseReceivedListener((resp) => {
      const data = resp.notification.request.content.data as PushData;
      const id = data.request_id;
      const role = useAuth.getState().activeRole;
      if (!id) return;
      if (role === 'worker') {
        if (data.type === 'offer.accepted') {
          router.push({ pathname: '/worker/job/[id]', params: { id } });
        } else {
          router.push('/worker/requests');
        }
      } else {
        router.push({ pathname: '/customer/finding', params: { id } });
      }
    });
    return () => sub.remove();
  }, []);
}
