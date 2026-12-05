import { router } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { ScrollView, View } from 'react-native';

import { useLogout, useMe, useUpdateName } from '@/api/hooks';
import type { Role } from '@/api/types';
import { displayPhone } from '@/lib/format';
import { useAuth } from '@/store/auth';
import { OfflineBanner } from './states';
import { Avatar, Button, Card, Divider, Field, Header, Screen, T } from './ui';
import type { ReactNode } from 'react';

function Row({ label, value }: { label: string; value: string }) {
  return (
    <View className="min-h-[44px] flex-row items-center justify-between">
      <T muted>{label}</T>
      <T weight="semibold">{value}</T>
    </View>
  );
}

/** Shared account screen for both apps; `extra` holds the role-specific section. */
export function AccountView({ role, extra }: { role: Role; extra?: ReactNode }) {
  const { t } = useTranslation();
  const user = useAuth((s) => s.user);
  const roles = useAuth((s) => s.roles);
  const setActiveRole = useAuth((s) => s.setActiveRole);
  const me = useMe();
  const logout = useLogout();
  const updateName = useUpdateName();
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(user?.name ?? '');

  const switchTo = (r: Role) => {
    setActiveRole(r);
    if (r === 'worker')
      router.replace(roles.includes('worker') ? '/worker/requests' : '/worker/onboarding');
    else router.replace('/customer/home');
  };

  return (
    <Screen>
      <OfflineBanner />
      <Header title={t('account.title')} />
      <ScrollView contentContainerClassName="gap-4 px-5 pb-10">
        <Card className="items-center gap-3 py-6">
          <Avatar name={user?.name} size={72} />
          {editing ? (
            <View className="w-full gap-3">
              <Field
                label={t('account.name')}
                value={name}
                onChangeText={setName}
                autoFocus
                maxLength={60}
              />
              <Button
                title={t('common.save')}
                size="md"
                loading={updateName.isPending}
                onPress={() =>
                  updateName.mutate(name.trim(), { onSuccess: () => setEditing(false) })
                }
                disabled={!name.trim()}
              />
            </View>
          ) : (
            <>
              <T weight="extrabold" size="xl">
                {user?.name ?? '—'}
              </T>
              <Button
                title={t('common.edit')}
                variant="ghost"
                size="md"
                icon="pencil"
                onPress={() => setEditing(true)}
              />
            </>
          )}
        </Card>

        <Card className="gap-1">
          <Row label={t('account.phone')} value={user ? displayPhone(user.phone) : '—'} />
          <Divider />
          <Row label={t('account.language')} value={t('account.english')} />
        </Card>

        {extra}

        {role === 'customer' ? (
          <Card className="gap-3">
            <T weight="bold" size="lg">
              {roles.includes('worker') || me.data?.worker_profile
                ? t('customer.openWorkerApp')
                : t('customer.becomeWorker')}
            </T>
            {!roles.includes('worker') ? <T muted>{t('customer.becomeWorkerSub')}</T> : null}
            <Button
              title={
                roles.includes('worker') ? t('customer.openWorkerApp') : t('customer.becomeWorker')
              }
              variant="teal"
              icon="account-hard-hat"
              onPress={() => switchTo('worker')}
            />
          </Card>
        ) : (
          <Button
            title={t('worker.switchToCustomer')}
            variant="secondary"
            icon="home-account"
            onPress={() => switchTo('customer')}
          />
        )}

        <Button
          title={t('common.logout')}
          variant="danger"
          icon="logout"
          loading={logout.isPending}
          onPress={() => logout.mutate(undefined, { onSettled: () => router.replace('/phone') })}
        />
      </ScrollView>
    </Screen>
  );
}
