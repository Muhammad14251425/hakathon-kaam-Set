import { router } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { View } from 'react-native';

import { useMe } from '@/api/hooks';
import { AccountView } from '@/components/AccountView';
import { ThumbsBar } from '@/components/rating';
import { TradeBadge } from '@/components/trade';
import { Button, Card, T } from '@/components/ui';

function WorkerProfileCard() {
  const { t } = useTranslation();
  const p = useMe().data?.worker_profile;
  if (!p) return null;
  return (
    <Card className="gap-3">
      <View className="flex-row items-center gap-3">
        <TradeBadge slug={p.trade_slug} />
        <View className="flex-1">
          <T weight="bold" size="lg">
            {t(`trades.${p.trade_slug}`)}
          </T>
          <T size="sm" muted>
            {p.base_area_name} · {t('common.km', { km: p.work_radius_km })}
            {p.experience_years
              ? ` · ${t('worker.experienceYears', { count: p.experience_years })}`
              : ''}
          </T>
        </View>
      </View>
      <ThumbsBar up={p.thumbs_up} down={p.thumbs_down} pct={p.pct_positive} />
      <Button
        title={t('worker.editProfile')}
        variant="secondary"
        size="md"
        icon="pencil"
        onPress={() => router.push('/worker/onboarding')}
      />
    </Card>
  );
}

export default function WorkerAccount() {
  return <AccountView role="worker" extra={<WorkerProfileCard />} />;
}
