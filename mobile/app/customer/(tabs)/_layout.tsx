import { Tabs } from 'expo-router';
import { useTranslation } from 'react-i18next';

import { tabIcon, useTabOptions } from '@/components/TabBar';

export default function CustomerTabs() {
  const { t } = useTranslation();
  return (
    <Tabs screenOptions={useTabOptions()}>
      <Tabs.Screen
        name="home"
        options={{ title: t('customer.tabHome'), tabBarIcon: tabIcon('home-variant') }}
      />
      <Tabs.Screen
        name="jobs"
        options={{ title: t('customer.tabJobs'), tabBarIcon: tabIcon('clipboard-text-outline') }}
      />
      <Tabs.Screen
        name="account"
        options={{ title: t('customer.tabAccount'), tabBarIcon: tabIcon('account-circle-outline') }}
      />
    </Tabs>
  );
}
