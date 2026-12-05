import { Tabs } from 'expo-router';
import type { ComponentProps } from 'react';
import type { ColorValue } from 'react-native';

import { useColors } from '@/theme/tokens';
import { Icon, type IconName } from './ui';

export function tabIcon(name: IconName) {
  // eslint-disable-next-line react/display-name
  return ({ color }: { color: ColorValue }) => (
    <Icon name={name} size={26} color={typeof color === 'string' ? color : undefined} />
  );
}

export function useTabOptions(): ComponentProps<typeof Tabs>['screenOptions'] {
  const c = useColors();
  return {
    headerShown: false,
    tabBarActiveTintColor: c.brand,
    tabBarInactiveTintColor: c.muted,
    tabBarStyle: { backgroundColor: c.bg, borderTopColor: c.line, minHeight: 64, paddingTop: 6 },
    tabBarLabelStyle: { fontFamily: 'PlusJakartaSans_600SemiBold', fontSize: 12 },
    sceneStyle: { backgroundColor: c.bg },
  };
}
