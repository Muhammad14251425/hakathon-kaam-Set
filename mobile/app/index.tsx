import { Redirect } from 'expo-router';

import { useAuth } from '@/store/auth';

/** Entry point: send the user to the right place for their session. */
export default function Index() {
  const token = useAuth((s) => s.accessToken);
  const activeRole = useAuth((s) => s.activeRole);
  const roles = useAuth((s) => s.roles);

  if (!token) return <Redirect href="/phone" />;
  if (!activeRole) return <Redirect href="/choose-role" />;
  if (activeRole === 'worker') {
    return roles.includes('worker') ? (
      <Redirect href="/worker/requests" />
    ) : (
      <Redirect href="/worker/onboarding" />
    );
  }
  return <Redirect href="/customer/home" />;
}
