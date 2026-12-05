import { Redirect, Stack } from 'expo-router';

import { useMe } from '@/api/hooks';
import { useLocationHeartbeat } from '@/lib/presence';
import { usePushRegistration } from '@/lib/push';
import { useAuth } from '@/store/auth';
import { useColors } from '@/theme/tokens';

export default function WorkerLayout() {
  const token = useAuth((s) => s.accessToken);
  const c = useColors();
  const me = useMe();
  const isWorker = !!me.data?.worker_profile;
  usePushRegistration(token && isWorker ? 'worker' : null);
  useLocationHeartbeat(!!me.data?.worker_profile?.is_online, 45_000);

  if (!token) return <Redirect href="/phone" />;
  return (
    <Stack screenOptions={{ headerShown: false, contentStyle: { backgroundColor: c.bg } }}>
      <Stack.Screen name="(tabs)" />
      <Stack.Screen name="onboarding" />
      <Stack.Screen name="job/[id]" />
    </Stack>
  );
}
