import { useTranslation } from 'react-i18next';
import { View } from 'react-native';

import type { Offer } from '@/api/types';
import { etaText, km, rs } from '@/lib/format';
import { useColors } from '@/theme/tokens';
import { ThumbsBar } from './rating';
import { Avatar, Button, Card, cx, Icon, T } from './ui';
import { VoicePlayer } from './voice';

export function OfferCard({
  offer,
  onAccept,
  accepting,
  disabled,
}: {
  offer: Offer;
  onAccept: () => void;
  accepting: boolean;
  disabled: boolean;
}) {
  const { t } = useTranslation();
  const c = useColors();
  const w = offer.worker;
  return (
    <Card className={cx('gap-3', offer.is_best_match && 'border-2 border-brand')}>
      {offer.is_best_match ? (
        <View className="absolute -top-3 left-4 flex-row items-center gap-1 rounded-full bg-brand px-3 py-1">
          <Icon name="star" size={14} color="#FFFFFF" />
          <T size="xs" weight="bold" className="text-white">
            {t('finding.bestMatch')}
          </T>
        </View>
      ) : null}
      <View className="flex-row items-center gap-3">
        <Avatar name={w.name} />
        <View className="flex-1">
          <T weight="bold" size="lg" numberOfLines={1}>
            {w.name ?? t(`trades.${w.trade_slug}`)}
          </T>
          <T size="sm" muted>
            {t('finding.jobsDone', { count: w.jobs_completed })} ·{' '}
            {t('finding.away', { km: km(offer.distance_km) })}
          </T>
        </View>
        <View className="items-end">
          <T weight="extrabold" size="xl">
            {t('common.rs', { amount: rs(offer.price_pkr) })}
          </T>
          <T size="sm" muted>
            {t('finding.eta', { eta: etaText(t, offer.eta_minutes) })}
          </T>
        </View>
      </View>

      <ThumbsBar up={w.thumbs_up} down={w.thumbs_down} pct={w.pct_positive} />

      {offer.note ? (
        <View className="flex-row gap-2 rounded-btn bg-soft p-3">
          <Icon name="format-quote-open" size={18} color={c.muted} />
          <T size="sm" className="flex-1">
            {offer.note}
          </T>
        </View>
      ) : null}
      {offer.voice_url ? <VoicePlayer uri={offer.voice_url} compact /> : null}

      <Button
        title={t('finding.accept')}
        icon="check-circle"
        onPress={onAccept}
        loading={accepting}
        disabled={disabled}
        accessibilityLabel={`${t('finding.accept')} ${w.name ?? ''}, ${t('common.rs', { amount: rs(offer.price_pkr) })}`}
      />
    </Card>
  );
}
