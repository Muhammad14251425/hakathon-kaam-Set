import { router, useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Alert,
  Linking,
  Platform,
  RefreshControl,
  ScrollView,
  TextInput,
  View,
} from 'react-native';

import { ApiError } from '@/api/client';
import { useCompleteJob, useStartJob, useWorkerCancelJob, useWorkerJob } from '@/api/hooks';
import { Map } from '@/components/Map';
import { StatusPill } from '@/components/RequestSummaryCard';
import { ErrorState, ListSkeleton, OfflineBanner } from '@/components/states';
import { Avatar, Button, Card, cx, Header, Icon, IconButton, Screen, T } from '@/components/ui';
import { VoicePlayer } from '@/components/voice';
import { rs } from '@/lib/format';
import { useLocationHeartbeat } from '@/lib/presence';
import { useColors } from '@/theme/tokens';

function openMaps(lat: number, lng: number) {
  const url =
    Platform.OS === 'ios'
      ? `comgooglemaps://?daddr=${lat},${lng}&directionsmode=driving`
      : `google.navigation:q=${lat},${lng}`;
  const web = `https://www.google.com/maps/dir/?api=1&destination=${lat},${lng}`;
  Linking.openURL(url).catch(() => void Linking.openURL(web));
}

export default function WorkerJobScreen() {
  const { t } = useTranslation();
  const c = useColors();
  const { id } = useLocalSearchParams<{ id: string }>();
  const q = useWorkerJob(id);
  const start = useStartJob();
  const complete = useCompleteJob();
  const cancel = useWorkerCancelJob();
  const [code, setCode] = useState('');
  const [codeError, setCodeError] = useState<string | null>(null);
  const job = q.data;

  // Live location to the customer every 15 s while en route.
  useLocationHeartbeat(job?.status === 'accepted', 15_000);

  if (q.isLoading)
    return (
      <Screen edges={['top', 'bottom']}>
        <ListSkeleton rows={2} />
      </Screen>
    );
  if (q.isError || !job) {
    return (
      <Screen edges={['top', 'bottom']}>
        <Header title={t('worker.activeJob')} onBack={() => router.back()} />
        <ErrorState error={q.error} onRetry={() => void q.refetch()} />
      </Screen>
    );
  }

  const submitCode = (value: string) => {
    setCodeError(null);
    start.mutate(
      { id: job.id, code: value },
      {
        onError: (e) => {
          setCode('');
          if (e instanceof ApiError && e.code === 'LOCKED') setCodeError(t('worker.locked'));
          else if (e instanceof ApiError && e.code === 'INVALID_START_CODE') {
            const left = typeof e.details?.attempts_left === 'number' ? e.details.attempts_left : 0;
            setCodeError(t('worker.wrongCode', { count: left }));
          } else setCodeError(e.message);
        },
      },
    );
  };

  const onCancel = () =>
    Alert.alert(t('job.cancelJob'), undefined, [
      { text: t('common.cancel'), style: 'cancel' },
      {
        text: t('job.cancelJob'),
        style: 'destructive',
        onPress: () => cancel.mutate(job.id, { onSuccess: () => router.back() }),
      },
    ]);

  return (
    <Screen edges={['top', 'bottom']}>
      <OfflineBanner />
      <Header
        title={t('worker.activeJob')}
        onBack={() => router.back()}
        right={<StatusPill status={job.status} />}
      />
      <ScrollView
        contentContainerClassName="gap-4 px-5 pb-8"
        keyboardShouldPersistTaps="handled"
        refreshControl={
          <RefreshControl
            refreshing={q.isRefetching}
            onRefresh={() => void q.refetch()}
            tintColor={c.brand}
          />
        }
      >
        <Card className="gap-3">
          <View className="flex-row items-center gap-3">
            <Avatar name={job.customer_first_name} size={52} />
            <View className="flex-1">
              <T size="sm" muted>
                {t('worker.customer')}
              </T>
              <T weight="bold" size="lg">
                {job.customer_first_name ?? '—'}
              </T>
            </View>
            {job.status === 'accepted' || job.status === 'in_progress' ? (
              <IconButton
                icon="phone"
                color={c.good}
                label={t('job.call')}
                onPress={() => void Linking.openURL(`tel:${job.customer_phone}`)}
              />
            ) : null}
          </View>
          <View className="flex-row gap-2">
            <Icon name="map-marker" size={20} color={c.brand} />
            <View className="flex-1">
              <T weight="semibold">{job.address_text}</T>
              <T size="sm" muted>
                {job.area_name}
              </T>
            </View>
          </View>
          {job.description ? <T size="sm">{job.description}</T> : null}
          {job.voice_url ? <VoicePlayer uri={job.voice_url} compact /> : null}
        </Card>

        <Map
          className="h-52"
          center={{ lat: job.lat, lng: job.lng }}
          markers={[
            {
              id: 'job',
              kind: 'job',
              lat: job.lat,
              lng: job.lng,
              title: job.customer_first_name ?? '',
            },
          ]}
          accessibilityLabel={job.address_text}
        />
        <Button
          title={t('worker.openMaps')}
          variant="secondary"
          icon="google-maps"
          onPress={() => openMaps(job.lat, job.lng)}
        />

        <Card className="flex-row items-center justify-between">
          <View>
            <T size="sm" muted>
              {t('job.agreedPrice')}
            </T>
            <T weight="extrabold" size="2xl">
              {t('common.rs', { amount: rs(job.price_pkr) })}
            </T>
          </View>
          <View className="rounded-full bg-good/10 px-3 py-1.5">
            <T size="sm" weight="bold" className="text-good">
              {t('job.cashAfter')}
            </T>
          </View>
        </Card>

        {job.status === 'accepted' ? (
          <Card className="gap-3">
            <T weight="bold" size="lg">
              {t('worker.enterStartCode')}
            </T>
            <T size="sm" muted>
              {t('worker.startCodeHint')}
            </T>
            <TextInput
              value={code}
              onChangeText={(v) => {
                const d = v.replace(/\D/g, '').slice(0, 4);
                setCode(d);
                if (d.length === 4 && !start.isPending) submitCode(d);
              }}
              keyboardType="number-pad"
              maxLength={4}
              accessibilityLabel={t('worker.enterStartCode')}
              placeholder="• • • •"
              placeholderTextColor={c.muted}
              className={cx(
                'h-16 rounded-btn border-2 bg-soft text-center font-jakarta-xb text-3xl tracking-[12px] text-ink',
                codeError ? 'border-bad' : 'border-line',
              )}
            />
            {codeError ? (
              <T className="text-bad" accessibilityRole="alert">
                {codeError}
              </T>
            ) : null}
            <Button
              title={t('worker.startJob')}
              icon="play"
              onPress={() => submitCode(code)}
              disabled={code.length !== 4}
              loading={start.isPending}
            />
          </Card>
        ) : null}

        {job.status === 'in_progress' ? (
          <Button
            title={t('worker.markDone')}
            icon="check-circle"
            loading={complete.isPending}
            onPress={() => complete.mutate(job.id)}
          />
        ) : null}

        {job.status === 'completed' || job.status === 'rated' ? (
          <View className="items-center gap-2 rounded-card bg-good/10 p-5">
            <Icon name="check-circle" size={44} color={c.good} />
            <T weight="bold" size="lg" className="text-center">
              {t('worker.jobDone', { price: rs(job.price_pkr) })}
            </T>
          </View>
        ) : null}

        {job.status === 'accepted' ? (
          <Button
            title={t('job.cancelJob')}
            variant="danger"
            size="md"
            icon="close"
            onPress={onCancel}
            loading={cancel.isPending}
          />
        ) : null}
      </ScrollView>
    </Screen>
  );
}
