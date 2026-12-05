import { useTranslation } from 'react-i18next';
import { View } from 'react-native';

import type { TradeSlug } from '@/api/types';
import { useColors } from '@/theme/tokens';
import { Card, Icon, T, type IconName } from './ui';

export const tradeIcons: Record<TradeSlug, IconName> = {
  ac: 'air-conditioner',
  plumber: 'pipe-wrench',
  electrician: 'lightning-bolt',
  mechanic: 'car-wrench',
  carpenter: 'hand-saw',
  painter: 'format-paint',
};

export function TradeBadge({ slug, size = 44 }: { slug: TradeSlug; size?: number }) {
  const c = useColors();
  return (
    <View
      className="items-center justify-center rounded-2xl bg-brand/10"
      style={{ width: size, height: size }}
    >
      <Icon name={tradeIcons[slug]} size={size * 0.55} color={c.brand} />
    </View>
  );
}

export function TradeTile({
  slug,
  onPress,
  selected,
}: {
  slug: TradeSlug;
  onPress: () => void;
  selected?: boolean;
}) {
  const { t } = useTranslation();
  return (
    <Card
      onPress={onPress}
      accessibilityLabel={t(`trades.${slug}`)}
      className={selected ? 'flex-1 border-2 border-brand' : 'flex-1'}
    >
      <TradeBadge slug={slug} size={52} />
      <T weight="bold" className="mt-3">
        {t(`trades.${slug}`)}
      </T>
    </Card>
  );
}
