import { Redirect, Stack } from 'expo-router';

import { usePushRegistration } from '@/lib/push';
import { useAuth } from '@/store/auth';
import { useColors } from '@/theme/tokens';

export default function CustomerLayout() {
  const token = useAuth((s) => s.accessToken);
  const c = useColors();
  usePushRegistration(token ? 'customer' : null);
  if (!token) return <Redirect href="/phone" />;
  return (
    <Stack screenOptions={{ headerShown: false, contentStyle: { backgroundColor: c.bg } }}>
      <Stack.Screen name="(tabs)" />
      <Stack.Screen name="new-request" options={{ animation: 'slide_from_bottom' }} />
      <Stack.Screen name="ai-intake" options={{ animation: 'slide_from_bottom' }} />
      <Stack.Screen name="finding" />
      <Stack.Screen name="job/[id]" />
      <Stack.Screen name="rate/[id]" options={{ animation: 'slide_from_bottom' }} />
    </Stack>
  );
}
