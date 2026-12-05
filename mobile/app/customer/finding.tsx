import { Redirect, router, useLocalSearchParams } from 'expo-router';
import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Alert, FlatList, RefreshControl, View } from 'react-native';

import { useAcceptOffer, useCancelRequest, usePreviewCount, useRequest } from '@/api/hooks';
import type { Offer } from '@/api/types';
import { Map } from '@/components/Map';
import { OfferCard } from '@/components/OfferCard';
import { StatusPill } from '@/components/RequestSummaryCard';
import { EmptyState, ErrorState, ListSkeleton, OfflineBanner } from '@/components/states';
import { Button, Chip, Header, Screen, T } from '@/components/ui';
import { useColors } from '@/theme/tokens';

type Sort = 'best' | 'price' | 'distance' | 'rating';

const sorters: Record<Sort, (a: Offer, b: Offer) => number> = {
  best: (a, b) => b.best_match_score - a.best_match_score,
  price: (a, b) => a.price_pkr - b.price_pkr,
  distance: (a, b) => a.distance_km - b.distance_km,
  rating: (a, b) =>
    (b.worker.pct_positive ?? 80) - (a.worker.pct_positive ?? 80) ||
    b.worker.jobs_completed - a.worker.jobs_completed,
};

export default function Finding() {
  const { t } = useTranslation();
  const c = useColors();
  const { id } = useLocalSearchParams<{ id: string }>();
  const req = useRequest(id, { poll: true });
  const accept = useAcceptOffer();
  const cancel = useCancelRequest();
  const [sort, setSort] = useState<Sort>('best');
  const [acceptingId, setAcceptingId] = useState<string | null>(null);
  const r = req.data;
  const preview = usePreviewCount(r?.trade_slug, r?.lat, r?.lng);

  const offers = useMemo(
    () => (r ? r.offers.filter((o) => o.status === 'active').sort(sorters[sort]) : []),
    [r, sort],
  );

  if (r && (r.status === 'accepted' || r.status === 'in_progress')) {
    return <Redirect href={{ pathname: '/customer/job/[id]', params: { id: r.id } }} />;
  }
  if (r?.status === 'completed') {
    return <Redirect href={{ pathname: '/customer/rate/[id]', params: { id: r.id } }} />;
  }

  const onAccept = (o: Offer) => {
    if (!r) return;
    setAcceptingId(o.id);
    accept.mutate(
      { requestId: r.id, offerId: o.id },
      {
        onSuccess: () => router.replace({ pathname: '/customer/job/[id]', params: { id: r.id } }),
        onError: (e) => Alert.alert(t('common.error'), e.message),
        onSettled: () => setAcceptingId(null),
      },
    );
  };

  const onCancel = () => {
    if (!r) return;
    Alert.alert(t('finding.cancelConfirm'), undefined, [
      { text: t('common.cancel'), style: 'cancel' },
      {
        text: t('finding.cancelRequest'),
        style: 'destructive',
        onPress: () => cancel.mutate(r.id, { onSuccess: () => router.replace('/customer/home') }),
      },
    ]);
  };

  const closed = r?.status === 'expired' || r?.status === 'cancelled';

  const header = r ? (
    <View className="gap-4 pb-2">
      <Map
        className="h-56"
        center={{ lat: r.lat, lng: r.lng }}
        radiusKm={r.search_radius_km}
        markers={[
          { id: 'me', kind: 'me', lat: r.lat, lng: r.lng },
          ...(preview.data?.workers ?? []).map((w, i) => ({
            id: `w${i}`,
            kind: 'dot' as const,
            ...w,
          })),
        ]}
        accessibilityLabel={`Map, ${r.search_radius_km} km around ${r.area_name}`}
      />
      <View className="flex-row items-center justify-between">
        <T weight="extrabold" size="xl" accessibilityLiveRegion="polite">
          {t('finding.offersSoFar', { count: offers.length })}
        </T>
        <StatusPill status={r.status} />
      </View>
      {!closed ? (
        <View className="flex-row flex-wrap gap-2">
          {(
            [
              ['best', 'finding.sortBest'],
              ['price', 'finding.sortPrice'],
              ['distance', 'finding.sortDistance'],
              ['rating', 'finding.sortRating'],
            ] as const
          ).map(([s, key]) => (
            <Chip key={s} label={t(key)} selected={sort === s} onPress={() => setSort(s)} />
          ))}
        </View>
      ) : null}
    </View>
  ) : undefined;

  return (
    <Screen edges={['top', 'bottom']}>
      <OfflineBanner />
      <Header title={t('finding.title')} onBack={() => router.replace('/customer/home')} />
      {req.isLoading ? (
        <ListSkeleton />
      ) : req.isError || !r ? (
        <ErrorState error={req.error} onRetry={() => void req.refetch()} />
      ) : (
        <FlatList
          data={closed ? [] : offers}
          keyExtractor={(o) => o.id}
          contentContainerClassName="gap-5 px-5 pb-6"
          ListHeaderComponent={header}
          refreshControl={
            <RefreshControl
              refreshing={req.isRefetching}
              onRefresh={() => void req.refetch()}
              tintColor={c.brand}
            />
          }
          renderItem={({ item }) => (
            <OfferCard
              offer={item}
              onAccept={() => onAccept(item)}
              accepting={acceptingId === item.id}
              disabled={!!acceptingId && acceptingId !== item.id}
            />
          )}
          ListEmptyComponent={
            closed ? (
              <EmptyState
                icon={r.status === 'expired' ? 'timer-sand-empty' : 'close-circle-outline'}
                title={r.status === 'expired' ? t('finding.expired') : t('finding.cancelled')}
                action={{
                  label: t('customer.tapAndSay'),
                  onPress: () => router.replace('/customer/new-request'),
                }}
              />
            ) : (
              <EmptyState icon="account-search" title={t('finding.waiting')} />
            )
          }
          ListFooterComponent={
            !closed ? (
              <Button
                title={t('finding.cancelRequest')}
                variant="danger"
                size="md"
                icon="close"
                onPress={onCancel}
                loading={cancel.isPending}
              />
            ) : undefined
          }
        />
      )}
    </Screen>
  );
}
