import { Redirect, router, useLocalSearchParams } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { Alert, Linking, RefreshControl, ScrollView, View } from 'react-native';

import { useCancelRequest, useRequest, useWorkerLocation } from '@/api/hooks';
import { Map } from '@/components/Map';
import { ThumbsBar } from '@/components/rating';
import { StatusPill } from '@/components/RequestSummaryCard';
import { ErrorState, ListSkeleton, OfflineBanner } from '@/components/states';
import { Avatar, Button, Card, Header, IconButton, Screen, T } from '@/components/ui';
import { firstName, rs } from '@/lib/format';
import { useColors } from '@/theme/tokens';

export default function CustomerJob() {
  const { t } = useTranslation();
  const c = useColors();
  const { id } = useLocalSearchParams<{ id: string }>();
  const req = useRequest(id, { poll: true });
  const r = req.data;
  const live = r?.status === 'accepted' || r?.status === 'in_progress';
  const wloc = useWorkerLocation(id, r?.status === 'accepted');
  const cancel = useCancelRequest();

  if (req.isLoading) {
    return (
      <Screen edges={['top', 'bottom']}>
        <ListSkeleton rows={2} />
      </Screen>
    );
  }
  if (req.isError || !r) {
    return (
      <Screen edges={['top', 'bottom']}>
        <Header title={t('job.title')} onBack={() => router.back()} />
        <ErrorState error={req.error} onRetry={() => void req.refetch()} />
      </Screen>
    );
  }
  if (r.status === 'open' || r.status === 'receiving_offers') {
    return <Redirect href={{ pathname: '/customer/finding', params: { id: r.id } }} />;
  }

  const offer = r.accepted_offer;
  const worker = offer?.worker;
  const name = firstName(worker?.name) || t(`trades.${r.trade_slug}`);
  const w = wloc.data;

  const onCancel = () =>
    Alert.alert(t('finding.cancelConfirm'), undefined, [
      { text: t('common.cancel'), style: 'cancel' },
      { text: t('job.cancelJob'), style: 'destructive', onPress: () => cancel.mutate(r.id) },
    ]);

  return (
    <Screen edges={['top', 'bottom']}>
      <OfflineBanner />
      <Header
        title={t('job.title')}
        onBack={() => router.replace('/customer/home')}
        right={<StatusPill status={r.status} />}
      />
      <ScrollView
        contentContainerClassName="gap-4 px-5 pb-8"
        refreshControl={
          <RefreshControl
            refreshing={req.isRefetching}
            onRefresh={() => void req.refetch()}
            tintColor={c.brand}
          />
        }
      >
        {r.status === 'accepted' ? (
          <View className="gap-2">
            <Map
              className="h-60"
              center={
                w
                  ? { lat: (w.lat + r.lat) / 2, lng: (w.lng + r.lng) / 2 }
                  : { lat: r.lat, lng: r.lng }
              }
              markers={[
                { id: 'me', kind: 'me', lat: r.lat, lng: r.lng, title: t('common.you') },
                ...(w
                  ? [{ id: 'worker', kind: 'worker' as const, lat: w.lat, lng: w.lng, title: name }]
                  : []),
              ]}
              route={
                w
                  ? [
                      { lat: w.lat, lng: w.lng },
                      { lat: r.lat, lng: r.lng },
                    ]
                  : undefined
              }
              accessibilityLabel={t('job.onTheWay', { name })}
            />
            {!w ? (
              <T size="sm" muted>
                {t('job.noLocation')}
              </T>
            ) : null}
          </View>
        ) : null}

        <T weight="extrabold" size="xl" accessibilityRole="header">
          {r.status === 'in_progress'
            ? t('job.working', { name })
            : r.status === 'accepted'
              ? t('job.onTheWay', { name })
              : t(`status.${r.status}`)}
        </T>

        {worker ? (
          <Card className="gap-3">
            <View className="flex-row items-center gap-3">
              <Avatar name={worker.name} size={56} />
              <View className="flex-1">
                <T weight="bold" size="lg">
                  {worker.name}
                </T>
                <T size="sm" muted>
                  {worker.trade_name} · {t('finding.jobsDone', { count: worker.jobs_completed })}
                </T>
              </View>
              {r.accepted_worker_phone && live ? (
                <IconButton
                  icon="phone"
                  label={t('job.call')}
                  color={c.good}
                  onPress={() => void Linking.openURL(`tel:${r.accepted_worker_phone}`)}
                />
              ) : null}
              {live ? (
                <IconButton
                  icon="message-text-outline"
                  label={t('job.chat')}
                  onPress={() => Alert.alert(t('job.chat'), t('common.comingSoon'))}
                />
              ) : null}
            </View>
            <ThumbsBar up={worker.thumbs_up} down={worker.thumbs_down} pct={worker.pct_positive} />
          </Card>
        ) : null}

        {offer ? (
          <Card className="flex-row items-center justify-between">
            <View>
              <T size="sm" muted>
                {t('job.agreedPrice')}
              </T>
              <T weight="extrabold" size="2xl">
                {t('common.rs', { amount: rs(offer.price_pkr) })}
              </T>
            </View>
            <View className="rounded-full bg-good/10 px-3 py-1.5">
              <T size="sm" weight="bold" className="text-good">
                {t('job.cashAfter')}
              </T>
            </View>
          </Card>
        ) : null}

        {r.status === 'accepted' && r.start_code ? (
          <View
            className="items-center gap-2 rounded-card bg-teal p-5"
            accessible
            accessibilityLabel={`${t('job.startCode')}: ${r.start_code.split('').join(' ')}`}
          >
            <T weight="bold" className="text-white/80">
              {t('job.startCode')}
            </T>
            <T
              weight="extrabold"
              className="text-white"
              style={{ fontSize: 52, letterSpacing: 14, lineHeight: 64 }}
            >
              {r.start_code}
            </T>
            <T size="sm" className="text-center text-white/80">
              {t('job.startCodeHint')}
            </T>
          </View>
        ) : null}

        {r.status === 'completed' ? (
          <Button
            title={t('job.workDone', { name })}
            icon="thumb-up"
            onPress={() => router.push({ pathname: '/customer/rate/[id]', params: { id: r.id } })}
          />
        ) : null}

        {r.status === 'accepted' ? (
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
