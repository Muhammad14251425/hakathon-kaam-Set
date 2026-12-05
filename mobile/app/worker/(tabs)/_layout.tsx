import { Redirect, Tabs } from 'expo-router';
import { useTranslation } from 'react-i18next';

import { useMe } from '@/api/hooks';
import { ListSkeleton } from '@/components/states';
import { tabIcon, useTabOptions } from '@/components/TabBar';
import { Screen } from '@/components/ui';

export default function WorkerTabs() {
  const { t } = useTranslation();
  const me = useMe();
  const options = useTabOptions();

  if (me.isLoading) {
    return (
      <Screen>
        <ListSkeleton />
      </Screen>
    );
  }
  if (me.data && !me.data.worker_profile) return <Redirect href="/worker/onboarding" />;

  return (
    <Tabs screenOptions={options}>
      <Tabs.Screen
        name="requests"
        options={{ title: t('worker.tabRequests'), tabBarIcon: tabIcon('bell-ring-outline') }}
      />
      <Tabs.Screen
        name="jobs"
        options={{ title: t('worker.tabJobs'), tabBarIcon: tabIcon('briefcase-outline') }}
      />
      <Tabs.Screen
        name="account"
        options={{ title: t('worker.tabAccount'), tabBarIcon: tabIcon('account-circle-outline') }}
      />
    </Tabs>
  );
}
