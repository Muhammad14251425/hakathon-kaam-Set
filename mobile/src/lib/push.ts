import { isRunningInExpoGo } from 'expo';
import Constants from 'expo-constants';
import * as Device from 'expo-device';
import { router } from 'expo-router';
import { useEffect } from 'react';
import { Platform } from 'react-native';

import { registerPushToken } from '@/api/hooks';
import type { Role } from '@/api/types';
import { useAuth } from '@/store/auth';

type NotificationsModule = typeof import('expo-notifications');

/**
 * Push needs a development/production build. Expo Go can't load expo-notifications (it lacks
 * native modules that package needs), so the module is only required outside Expo Go;
 * in Expo Go the app relies on the WebSocket for live updates.
 */
export const pushSupported = !isRunningInExpoGo();

let mod: NotificationsModule | null = null;

function notifications(): NotificationsModule | null {
  if (!pushSupported) return null;
  if (!mod) {
    // Lazy on purpose: a static import would crash at startup in Expo Go.
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    mod = require('expo-notifications') as NotificationsModule;
    mod.setNotificationHandler({
      handleNotification: async () => ({
        shouldShowBanner: true,
        shouldShowList: true,
        shouldPlaySound: true,
        shouldSetBadge: false,
      }),
    });
  }
  return mod;
}

export type PushPermission = 'granted' | 'denied' | 'undetermined';

async function getToken(N: NotificationsModule): Promise<string | null> {
  if (!Device.isDevice) return null;
  if (Platform.OS === 'android') {
    await N.setNotificationChannelAsync('default', {
      name: 'Jobs and offers',
      importance: N.AndroidImportance.HIGH,
      lightColor: '#F25C05',
    });
  }
  const projectId =
    Constants.expoConfig?.extra?.eas?.projectId ?? Constants.easConfig?.projectId ?? undefined;
  try {
    const { data } = await N.getExpoPushTokenAsync(projectId ? { projectId } : {});
    return data;
  } catch {
    // No EAS project id in a local dev build: push is unavailable, realtime still works.
    return null;
  }
}

async function ensurePushPermission(N: NotificationsModule): Promise<PushPermission> {
  const current = await N.getPermissionsAsync();
  if (current.granted) return 'granted';
  if (!current.canAskAgain) return 'denied';
  const asked = await N.requestPermissionsAsync();
  return asked.granted ? 'granted' : asked.canAskAgain ? 'undetermined' : 'denied';
}

/** Registers this device's Expo push token for the active role. */
export function usePushRegistration(role: Role | null) {
  const token = useAuth((s) => s.accessToken);
  useEffect(() => {
    const N = notifications();
    if (!role || !token || !N) return;
    let cancelled = false;
    void (async () => {
      if ((await ensurePushPermission(N)) !== 'granted') return;
      const pushToken = await getToken(N);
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
    const N = notifications();
    if (!N) return;
    const sub = N.addNotificationResponseReceivedListener((resp) => {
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
