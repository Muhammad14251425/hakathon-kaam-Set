import { router } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { FlatList, RefreshControl, View } from 'react-native';

import { useMyRequests } from '@/api/hooks';
import { RequestSummaryCard } from '@/components/RequestSummaryCard';
import { EmptyState, ErrorState, ListSkeleton, OfflineBanner } from '@/components/states';
import { Header, Screen } from '@/components/ui';
import { useColors } from '@/theme/tokens';

export default function CustomerJobs() {
  const { t } = useTranslation();
  const c = useColors();
  const q = useMyRequests();
  const items = q.data?.pages.flatMap((p) => p.items) ?? [];

  return (
    <Screen>
      <OfflineBanner />
      <Header title={t('customer.tabJobs')} />
      {q.isLoading ? (
        <ListSkeleton />
      ) : q.isError ? (
        <ErrorState error={q.error} onRetry={() => void q.refetch()} />
      ) : (
        <FlatList
          data={items}
          keyExtractor={(r) => r.id}
          contentContainerClassName="gap-3 px-5 pb-8"
          renderItem={({ item }) => <RequestSummaryCard r={item} />}
          onEndReached={() => q.hasNextPage && !q.isFetchingNextPage && void q.fetchNextPage()}
          onEndReachedThreshold={0.4}
          refreshControl={
            <RefreshControl
              refreshing={q.isRefetching}
              onRefresh={() => void q.refetch()}
              tintColor={c.brand}
            />
          }
          ListEmptyComponent={
            <EmptyState
              icon="clipboard-text-outline"
              title={t('customer.noJobs')}
              sub={t('customer.noJobsSub')}
              action={{
                label: t('customer.tapAndSay'),
                onPress: () => router.push('/customer/new-request'),
              }}
            />
          }
          ListFooterComponent={q.isFetchingNextPage ? <View className="h-16" /> : undefined}
        />
      )}
    </Screen>
  );
}
