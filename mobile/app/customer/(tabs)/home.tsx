import { router } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { Pressable, RefreshControl, ScrollView, View } from 'react-native';

import { useMyRequests } from '@/api/hooks';
import { TRADE_SLUGS, type TradeSlug } from '@/api/types';
import { RequestSummaryCard } from '@/components/RequestSummaryCard';
import { OfflineBanner } from '@/components/states';
import { TradeTile } from '@/components/trade';
import { Icon, Screen, SectionTitle, Skeleton, T } from '@/components/ui';
import { firstName } from '@/lib/format';
import { useCurrentLocation } from '@/lib/location';
import { useAuth } from '@/store/auth';
import { useColors } from '@/theme/tokens';

export default function CustomerHome() {
  const { t } = useTranslation();
  const c = useColors();
  const user = useAuth((s) => s.user);
  const loc = useCurrentLocation();
  const mine = useMyRequests();
  const last = mine.data?.pages[0]?.items[0];

  const newRequest = (params: { mode: 'ai' | 'manual'; trade?: TradeSlug; record?: '1' }) =>
    router.push({ pathname: '/customer/new-request', params });

  // Pair the trades into rows of two for the grid.
  const rows: TradeSlug[][] = [];
  for (let i = 0; i < TRADE_SLUGS.length; i += 2) rows.push(TRADE_SLUGS.slice(i, i + 2));

  return (
    <Screen>
      <OfflineBanner />
      <ScrollView
        contentContainerClassName="gap-6 p-5 pb-10"
        refreshControl={
          <RefreshControl
            refreshing={mine.isRefetching}
            onRefresh={() => void mine.refetch()}
            tintColor={c.brand}
          />
        }
      >
        <View className="gap-2">
          <T weight="extrabold" size="2xl" accessibilityRole="header">
            {user?.name
              ? t('customer.greeting', { name: firstName(user.name) })
              : t('customer.greetingNoName')}
          </T>
          <Pressable
            accessibilityRole="button"
            accessibilityLabel={loc.area ?? t('customer.locationRetry')}
            onPress={() => void loc.locate()}
            className="min-h-[44px] flex-row items-center gap-2 self-start rounded-full bg-soft px-4"
          >
            <Icon name="map-marker" size={18} color={c.brand} />
            <T weight="semibold" size="sm" numberOfLines={1} className="max-w-[260px]">
              {loc.perm === 'denied'
                ? t('permission.location')
                : (loc.area ??
                  (loc.loading ? t('customer.locating') : t('customer.locationRetry')))}
            </T>
          </Pressable>
        </View>

        <Pressable
          accessibilityRole="button"
          accessibilityLabel={t('customer.tapAndSay')}
          onPress={() => router.push('/customer/ai-intake')}
          className="items-center gap-4 rounded-card bg-brand px-6 py-8 active:bg-brand-dark"
        >
          <View className="h-24 w-24 items-center justify-center rounded-full bg-white/20">
            <View className="h-[72px] w-[72px] items-center justify-center rounded-full bg-white">
              <Icon name="microphone" size={40} color={c.brand} />
            </View>
          </View>
          <View className="items-center gap-1">
            <T weight="extrabold" size="xl" className="text-center text-white">
              {t('customer.tapAndSay')}
            </T>
            <T size="sm" className="text-white/80">
              {t('customer.tapAndSaySub')}
            </T>
          </View>
        </Pressable>

        <View>
          <SectionTitle>{t('customer.orPickTrade')}</SectionTitle>
          <View className="gap-3">
            {rows.map((row) => (
              <View key={row.join()} className="flex-row gap-3">
                {row.map((slug) => (
                  <TradeTile
                    key={slug}
                    slug={slug}
                    onPress={() => newRequest({ mode: 'manual', trade: slug })}
                  />
                ))}
              </View>
            ))}
          </View>
        </View>

        {mine.isLoading ? (
          <Skeleton className="h-28 w-full rounded-card" />
        ) : last ? (
          <View>
            <SectionTitle>{t('customer.lastJob')}</SectionTitle>
            <RequestSummaryCard r={last} />
          </View>
        ) : null}
      </ScrollView>
    </Screen>
  );
}
