import * as Location from 'expo-location';
import { router } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { FlatList, RefreshControl, Switch, View } from 'react-native';

import {
  useFeed,
  useMe,
  useSaveWorkerProfile,
  useSetOnline,
  useSkipRequest,
  useWorkerJobs,
} from '@/api/hooks';
import type { FeedItem, RadiusKm } from '@/api/types';
import { FeedCard } from '@/components/FeedCard';
import { OfferSheet } from '@/components/OfferSheet';
import { StatBox } from '@/components/rating';
import {
  EmptyState,
  ErrorState,
  ListSkeleton,
  OfflineBanner,
  PermissionDenied,
} from '@/components/states';
import { Avatar, Card, Chip, Icon, Screen, T } from '@/components/ui';
import { useAuth } from '@/store/auth';
import { useColors } from '@/theme/tokens';

export default function WorkerRequests() {
  const { t } = useTranslation();
  const c = useColors();
  const user = useAuth((s) => s.user);
  const me = useMe();
  const profile = me.data?.worker_profile;
  const online = !!profile?.is_online;
  const feed = useFeed(online);
  const jobs = useWorkerJobs();
  const setOnline = useSetOnline();
  const saveProfile = useSaveWorkerProfile();
  const skip = useSkipRequest();
  const [sheetItem, setSheetItem] = useState<FeedItem | null>(null);
  const [locDenied, setLocDenied] = useState(false);

  const activeJob = jobs.data?.pages
    .flatMap((p) => p.items)
    .find((j) => j.status === 'accepted' || j.status === 'in_progress');

  async function toggleOnline(next: boolean) {
    if (!next) {
      setOnline.mutate({ is_online: false });
      return;
    }
    const perm = await Location.requestForegroundPermissionsAsync();
    if (!perm.granted) {
      setLocDenied(true);
      return;
    }
    setLocDenied(false);
    const pos = await Location.getCurrentPositionAsync({
      accuracy: Location.Accuracy.Balanced,
    }).catch(() => null);
    setOnline.mutate({ is_online: true, lat: pos?.coords.latitude, lng: pos?.coords.longitude });
  }

  function setRadius(r: RadiusKm) {
    if (!profile || profile.work_radius_km === r) return;
    saveProfile.mutate({
      trade_slug: profile.trade_slug,
      cnic: profile.cnic,
      experience_years: profile.experience_years,
      bio: profile.bio,
      base_lat: profile.base_lat,
      base_lng: profile.base_lng,
      base_area_name: profile.base_area_name,
      work_radius_km: r,
    });
  }

  const items = feed.data?.pages.flatMap((p) => p.items) ?? [];

  const header = (
    <View className="gap-4 pb-2">
      <View className="flex-row items-center gap-3">
        <Avatar name={user?.name} size={52} />
        <View className="flex-1">
          <T weight="extrabold" size="lg" numberOfLines={1}>
            {user?.name}
          </T>
          <T size="sm" muted>
            {profile ? t(`trades.${profile.trade_slug}`) : ''}
          </T>
        </View>
        <View className="items-center">
          <Switch
            value={online}
            onValueChange={(v) => void toggleOnline(v)}
            disabled={setOnline.isPending}
            trackColor={{ true: c.good, false: c.line }}
            thumbColor="#FFFFFF"
            accessibilityLabel={online ? t('worker.online') : t('worker.offline')}
          />
          <T size="xs" weight="bold" className={online ? 'text-good' : 'text-muted'}>
            {online ? t('worker.online') : t('worker.offline')}
          </T>
        </View>
      </View>

      <View className="flex-row gap-3">
        <StatBox
          icon="thumb-up"
          color={c.good}
          value={profile?.thumbs_up ?? 0}
          label={t('worker.thumbsUp')}
        />
        <StatBox
          icon="thumb-down"
          color={c.bad}
          value={profile?.thumbs_down ?? 0}
          label={t('worker.thumbsDown')}
        />
        <StatBox
          icon="check-decagram"
          color={c.teal}
          value={profile?.jobs_completed ?? 0}
          label={t('worker.jobsDone')}
        />
      </View>

      <View className="gap-2">
        <T weight="semibold" size="sm" muted>
          {t('worker.workRadius')}
        </T>
        <View className="flex-row gap-2">
          {([1, 3, 5] as RadiusKm[]).map((r) => (
            <Chip
              key={r}
              className="flex-1"
              label={t('common.km', { km: r })}
              selected={profile?.work_radius_km === r}
              onPress={() => setRadius(r)}
            />
          ))}
        </View>
      </View>

      {locDenied ? (
        <PermissionDenied message={t('permission.location')} icon="map-marker-off" />
      ) : null}

      {activeJob ? (
        <Card
          className="flex-row items-center gap-3 border-2 border-teal"
          onPress={() =>
            router.push({ pathname: '/worker/job/[id]', params: { id: activeJob.id } })
          }
          accessibilityLabel={t('worker.activeJob')}
        >
          <Icon name="briefcase-clock" size={28} color={c.teal} />
          <View className="flex-1">
            <T weight="bold">{t('worker.activeJob')}</T>
            <T size="sm" muted numberOfLines={1}>
              {activeJob.area_name} · {t(`status.${activeJob.status}`)}
            </T>
          </View>
          <Icon name="chevron-right" color={c.muted} />
        </Card>
      ) : null}
    </View>
  );

  return (
    <Screen>
      <OfflineBanner />
      {me.isLoading ? (
        <ListSkeleton />
      ) : (
        <FlatList
          data={online ? items : []}
          keyExtractor={(i) => i.id}
          contentContainerClassName="gap-4 px-5 pb-8 pt-3"
          ListHeaderComponent={header}
          refreshControl={
            <RefreshControl
              refreshing={feed.isRefetching}
              onRefresh={() => {
                void me.refetch();
                void feed.refetch();
                void jobs.refetch();
              }}
              tintColor={c.brand}
            />
          }
          onEndReached={() =>
            feed.hasNextPage && !feed.isFetchingNextPage && void feed.fetchNextPage()
          }
          renderItem={({ item }) => (
            <FeedCard
              item={item}
              onOffer={() => setSheetItem(item)}
              onSkip={() => skip.mutate(item.id)}
              skipping={skip.isPending && skip.variables === item.id}
            />
          )}
          ListEmptyComponent={
            !online ? (
              <EmptyState
                icon="power-sleep"
                title={t('worker.offline')}
                sub={t('worker.goOnlineHint')}
              />
            ) : feed.isLoading ? (
              <ListSkeleton rows={2} />
            ) : feed.isError ? (
              <ErrorState error={feed.error} onRetry={() => void feed.refetch()} />
            ) : (
              <EmptyState
                icon="bell-sleep-outline"
                title={t('worker.noRequests')}
                sub={t('worker.noRequestsSub')}
              />
            )
          }
        />
      )}
      <OfferSheet item={sheetItem} onClose={() => setSheetItem(null)} />
    </Screen>
  );
}
