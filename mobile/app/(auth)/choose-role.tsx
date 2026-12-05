import { Redirect, router } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Pressable, ScrollView, View } from 'react-native';

import type { Role } from '@/api/types';
import { useUpdateName } from '@/api/hooks';
import { Button, cx, Field, Icon, Screen, T, type IconName } from '@/components/ui';
import { useAuth } from '@/store/auth';
import { useColors } from '@/theme/tokens';

function RoleCard({
  icon,
  title,
  sub,
  selected,
  onPress,
}: {
  icon: IconName;
  title: string;
  sub: string;
  selected: boolean;
  onPress: () => void;
}) {
  const c = useColors();
  return (
    <Pressable
      accessibilityRole="radio"
      accessibilityState={{ checked: selected }}
      accessibilityLabel={`${title}. ${sub}`}
      onPress={onPress}
      className={cx(
        'flex-row items-center gap-4 rounded-card border-2 p-5',
        selected ? 'border-brand bg-brand/10' : 'border-line bg-bg',
      )}
    >
      <View
        className={cx(
          'h-16 w-16 items-center justify-center rounded-2xl',
          selected ? 'bg-brand' : 'bg-soft',
        )}
      >
        <Icon name={icon} size={34} color={selected ? '#FFFFFF' : c.ink} />
      </View>
      <View className="flex-1 gap-1">
        <T weight="bold" size="lg">
          {title}
        </T>
        <T muted size="sm">
          {sub}
        </T>
      </View>
    </Pressable>
  );
}

export default function ChooseRole() {
  const { t } = useTranslation();
  const token = useAuth((s) => s.accessToken);
  const user = useAuth((s) => s.user);
  const setActiveRole = useAuth((s) => s.setActiveRole);
  const updateName = useUpdateName();
  const [name, setName] = useState(user?.name ?? '');
  const [role, setRole] = useState<Role | null>(null);
  const [error, setError] = useState<string | null>(null);

  if (!token) return <Redirect href="/phone" />;

  async function onContinue() {
    if (!role) return;
    setError(null);
    try {
      if (name.trim() && name.trim() !== user?.name) await updateName.mutateAsync(name.trim());
      setActiveRole(role);
      router.replace(role === 'worker' ? '/worker/onboarding' : '/customer/home');
    } catch {
      setError(t('common.error'));
    }
  }

  return (
    <Screen edges={['top', 'bottom']}>
      <ScrollView
        contentContainerClassName="gap-5 px-6 pb-6 pt-10"
        keyboardShouldPersistTaps="handled"
      >
        <T weight="extrabold" size="3xl" accessibilityRole="header">
          {t('auth.chooseRoleTitle')}
        </T>
        <Field
          label={t('auth.nameLabel')}
          placeholder={t('auth.namePlaceholder')}
          value={name}
          onChangeText={setName}
          autoCapitalize="words"
          textContentType="name"
          maxLength={60}
        />
        <View className="gap-3" accessibilityRole="radiogroup">
          <RoleCard
            icon="home-account"
            title={t('auth.roleCustomer')}
            sub={t('auth.roleCustomerSub')}
            selected={role === 'customer'}
            onPress={() => setRole('customer')}
          />
          <RoleCard
            icon="account-hard-hat"
            title={t('auth.roleWorker')}
            sub={t('auth.roleWorkerSub')}
            selected={role === 'worker'}
            onPress={() => setRole('worker')}
          />
        </View>
        {error ? <T className="text-bad">{error}</T> : null}
      </ScrollView>
      <View className="px-6 pb-6">
        <Button
          title={t('common.continue')}
          onPress={() => void onContinue()}
          disabled={!role}
          loading={updateName.isPending}
        />
      </View>
    </Screen>
  );
}
