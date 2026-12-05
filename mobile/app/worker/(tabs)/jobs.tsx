import { router } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { FlatList, RefreshControl, View } from 'react-native';

import { useWorkerJobs } from '@/api/hooks';
import { StatBox } from '@/components/rating';
import { StatusPill } from '@/components/RequestSummaryCard';
import { EmptyState, ErrorState, ListSkeleton, OfflineBanner } from '@/components/states';
import { TradeBadge } from '@/components/trade';
import { Card, Header, Icon, Screen, T } from '@/components/ui';
import { rs, timeAgo } from '@/lib/format';
import { useColors } from '@/theme/tokens';

export default function WorkerJobs() {
  const { t } = useTranslation();
  const c = useColors();
  const q = useWorkerJobs();
  const first = q.data?.pages[0];
  const items = q.data?.pages.flatMap((p) => p.items) ?? [];

  return (
    <Screen>
      <OfflineBanner />
      <Header title={t('worker.tabJobs')} />
      {q.isLoading ? (
        <ListSkeleton />
      ) : q.isError ? (
        <ErrorState error={q.error} onRetry={() => void q.refetch()} />
      ) : (
        <FlatList
          data={items}
          keyExtractor={(j) => j.id}
          contentContainerClassName="gap-3 px-5 pb-8"
          ListHeaderComponent={
            <View className="gap-3 pb-2">
              <View className="gap-1 rounded-card bg-brand p-5">
                <T weight="semibold" className="text-white/80">
                  {t('worker.thisMonth')} · {t('worker.earnings')}
                </T>
                <T weight="extrabold" size="4xl" className="text-white">
                  {t('common.rs', { amount: rs(first?.month_earnings_pkr ?? 0) })}
                </T>
              </View>
              <View className="flex-row gap-3">
                <StatBox
                  icon="briefcase-check"
                  color={c.teal}
                  value={first?.month_jobs ?? 0}
                  label={t('worker.jobsDone')}
                />
                <StatBox
                  icon="thumb-up"
                  color={c.good}
                  value={
                    first?.pct_positive === null || first?.pct_positive === undefined
                      ? '—'
                      : `${Math.round(first.pct_positive)}%`
                  }
                  label={t('worker.positive')}
                />
              </View>
            </View>
          }
          renderItem={({ item }) => (
            <Card
              className="flex-row items-center gap-3"
              onPress={() => router.push({ pathname: '/worker/job/[id]', params: { id: item.id } })}
              accessibilityLabel={`${item.area_name}, ${t(`status.${item.status}`)}`}
            >
              <TradeBadge slug={item.trade_slug} />
              <View className="flex-1 gap-1">
                <T weight="bold" numberOfLines={1}>
                  {item.description || item.area_name}
                </T>
                <T size="sm" muted numberOfLines={1}>
                  {item.customer_first_name ?? ''} ·{' '}
                  {timeAgo(t, item.completed_at ?? item.accepted_at ?? new Date().toISOString())}
                </T>
                <StatusPill status={item.status} />
              </View>
              <View className="items-end gap-1">
                <T weight="extrabold">{t('common.rs', { amount: rs(item.price_pkr) })}</T>
                {item.rating ? (
                  <Icon
                    name={item.rating.is_positive ? 'thumb-up' : 'thumb-down'}
                    size={18}
                    color={item.rating.is_positive ? c.good : c.bad}
                  />
                ) : null}
              </View>
            </Card>
          )}
          onEndReached={() => q.hasNextPage && !q.isFetchingNextPage && void q.fetchNextPage()}
          refreshControl={
            <RefreshControl
              refreshing={q.isRefetching}
              onRefresh={() => void q.refetch()}
              tintColor={c.brand}
            />
          }
          ListEmptyComponent={
            <EmptyState
              icon="briefcase-outline"
              title={t('worker.noJobs')}
              sub={t('worker.noJobsSub')}
            />
          }
        />
      )}
    </Screen>
  );
}
