import { useTranslation } from 'react-i18next';
import { Pressable, View } from 'react-native';

import type { FeedItem } from '@/api/types';
import { etaText, km, rs, timeAgo } from '@/lib/format';
import { useColors } from '@/theme/tokens';
import { TradeBadge } from './trade';
import { Button, Card, Icon, T } from './ui';
import { VoicePlayer } from './voice';
import { MediaStrip } from './MediaStrip';
import { IntakeSummary } from './IntakeSummary';

export function FeedCard({
  item,
  onOffer,
  onSkip,
  skipping,
}: {
  item: FeedItem;
  onOffer: () => void;
  onSkip: () => void;
  skipping: boolean;
}) {
  const { t } = useTranslation();
  const c = useColors();
  const est = item.ai_estimate;
  const offer = item.my_offer;
  const title = item.description || est?.issue || t(`trades.${item.trade_slug}`);

  return (
    <View className="gap-2">
      <Card className="gap-3">
        <View className="flex-row items-start gap-3">
          <TradeBadge slug={item.trade_slug} />
          <View className="flex-1 gap-0.5">
            <T weight="bold" size="lg" numberOfLines={2}>
              {title}
            </T>
            <View className="flex-row flex-wrap items-center gap-x-2">
              <Icon name="map-marker" size={14} color={c.brand} />
              <T size="sm" weight="semibold">
                {t('common.km', { km: km(item.distance_km) })}
              </T>
              <T size="sm" muted numberOfLines={1} className="flex-shrink">
                · {item.area_name} · {timeAgo(t, item.created_at)}
              </T>
            </View>
          </View>
          <View className="rounded-full bg-soft px-2.5 py-1">
            <T size="xs" weight="bold">
              {t(`when.${item.when_slot}`)}
            </T>
          </View>
        </View>

        {item.voice_url ? <VoicePlayer uri={item.voice_url} /> : null}
        <MediaStrip urls={item.media_urls} />

        {item.ai_intake ? <IntakeSummary intake={item.ai_intake} audience="worker" /> : null}

        {est && !item.ai_intake ? (
          <View className="flex-row items-center gap-2 rounded-btn bg-teal/10 px-3 py-2">
            <Icon name="creation" size={16} color={c.teal} />
            <T size="sm" weight="semibold" className="flex-1 text-teal" numberOfLines={2}>
              {t('worker.aiLine', {
                job: est.usual_job,
                min: rs(est.price_min_pkr),
                max: rs(est.price_max_pkr),
              })}
            </T>
          </View>
        ) : null}

        {offer && offer.status === 'closed' ? (
          <T weight="semibold" muted>
            {t('worker.offerClosed')}
          </T>
        ) : offer && offer.status === 'active' ? (
          <Pressable
            accessibilityRole="button"
            accessibilityHint={t('common.edit')}
            onPress={onOffer}
            className="min-h-[48px] flex-row items-center gap-2 rounded-btn bg-brand/10 px-3"
          >
            <Icon name="clock-outline" size={18} color={c.brand} />
            <T weight="bold" size="sm" className="flex-1 text-brand">
              {t('worker.offerSent', {
                price: rs(offer.price_pkr),
                eta: etaText(t, offer.eta_minutes),
              })}
            </T>
            <Icon name="pencil" size={18} color={c.brand} />
          </Pressable>
        ) : (
          <View className="flex-row gap-3">
            <Button
              title={t('worker.skip')}
              variant="secondary"
              className="flex-1"
              onPress={onSkip}
              loading={skipping}
            />
            <Button
              title={t('worker.sendOffer')}
              className="flex-[2]"
              icon="send"
              onPress={onOffer}
            />
          </View>
        )}
      </Card>
      <View className="flex-row items-center gap-1.5 px-2">
        <Icon name="lock-outline" size={14} color={c.muted} />
        <T size="xs" muted>
          {t('worker.addressAfterAccept')}
        </T>
      </View>
    </View>
  );
}
