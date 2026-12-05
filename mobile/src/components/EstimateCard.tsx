import { useTranslation } from 'react-i18next';
import { ActivityIndicator, Pressable, View } from 'react-native';

import type { Estimate, TradeSlug } from '@/api/types';
import { rs } from '@/lib/format';
import { useColors } from '@/theme/tokens';
import { TradeBadge } from './trade';
import { Icon, T } from './ui';

function Row({ label, value }: { label: string; value: string }) {
  return (
    <View className="flex-row gap-3" accessible accessibilityLabel={`${label}: ${value}`}>
      <T size="sm" muted className="w-28">
        {label}
      </T>
      <T size="sm" weight="semibold" className="flex-1">
        {value}
      </T>
    </View>
  );
}

export function EstimateCard({
  estimate,
  loading,
  trade,
  onChangeTrade,
}: {
  estimate: Estimate | null;
  loading: boolean;
  trade: TradeSlug | null;
  onChangeTrade: () => void;
}) {
  const { t } = useTranslation();
  const c = useColors();
  return (
    <View className="gap-3 rounded-card border border-teal/30 bg-teal/5 p-4">
      <View className="flex-row items-center gap-2">
        <Icon name="creation" size={20} color={c.teal} />
        <T weight="bold" className="flex-1 text-teal">
          {t('newRequest.estimateTitle')}
        </T>
        {loading ? <ActivityIndicator color={c.teal} /> : null}
      </View>

      {estimate ? (
        <>
          <Row label={t('newRequest.issue')} value={estimate.issue} />
          <Row label={t('newRequest.likelyCause')} value={estimate.likely_cause} />
          <Row label={t('newRequest.usualJob')} value={estimate.usual_job} />
          <View className="flex-row gap-3">
            <View className="flex-1 rounded-btn bg-bg p-3">
              <T size="xs" muted>
                {t('newRequest.fairPrice')}
              </T>
              <T weight="extrabold" size="lg">
                {t('common.rs', {
                  amount: `${rs(estimate.price_min_pkr)}–${rs(estimate.price_max_pkr)}`,
                })}
              </T>
            </View>
            <View className="flex-1 rounded-btn bg-bg p-3">
              <T size="xs" muted>
                {t('newRequest.time')}
              </T>
              <T weight="extrabold" size="lg">
                {estimate.duration_text}
              </T>
            </View>
          </View>
        </>
      ) : (
        <T size="sm" muted>
          {loading ? t('newRequest.estimating') : t('newRequest.estimateNeedInput')}
        </T>
      )}

      <View className="flex-row items-center gap-3 border-t border-teal/20 pt-3">
        {trade ? <TradeBadge slug={trade} size={36} /> : null}
        <View className="flex-1">
          <T size="xs" muted>
            {t('newRequest.detectedTrade')}
          </T>
          <T weight="bold">{trade ? t(`trades.${trade}`) : t('newRequest.pickTrade')}</T>
        </View>
        <Pressable
          accessibilityRole="button"
          accessibilityLabel={`${t('common.change')} ${t('newRequest.detectedTrade')}`}
          onPress={onChangeTrade}
          className="min-h-[44px] justify-center px-2"
        >
          <T weight="bold" className="text-brand">
            {t('common.change')}
          </T>
        </Pressable>
      </View>
    </View>
  );
}
