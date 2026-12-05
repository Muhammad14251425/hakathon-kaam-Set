import { useTranslation } from 'react-i18next';
import { View } from 'react-native';

import { useColors } from '@/theme/tokens';
import type { MapProps } from './Map';
import { cx, Icon, T } from './ui';

/** Shown where a real map can't render (web, or an Android build without a Google Maps key). */
export function MapFallback({
  center,
  radiusKm,
  markers = [],
  className,
  accessibilityLabel,
}: MapProps) {
  const { t } = useTranslation();
  const c = useColors();
  const others = markers.filter((m) => m.kind === 'worker' || m.kind === 'dot').length;
  return (
    <View
      accessibilityLabel={accessibilityLabel}
      className={cx(
        'items-center justify-center gap-1 rounded-card border border-line bg-soft',
        className,
      )}
    >
      <Icon name="map-marker-radius" size={40} color={c.brand} />
      <T size="sm" weight="semibold">
        {radiusKm ? t('map.withinKm', { km: radiusKm }) : t('map.location')}
      </T>
      <T size="xs" muted>
        {center.lat.toFixed(4)}, {center.lng.toFixed(4)}
        {others ? ` · ${t('map.nearby', { count: others })}` : ''}
      </T>
    </View>
  );
}
