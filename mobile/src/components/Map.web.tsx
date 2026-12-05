import { View } from 'react-native';

import { useColors } from '@/theme/tokens';
import type { MapProps } from './Map';
import { cx, Icon, T } from './ui';

export type { MapMarker, MapProps } from './Map';

/** react-native-maps has no web support; show a simple placeholder so web previews still work. */
export function Map({ center, radiusKm, markers = [], className, accessibilityLabel }: MapProps) {
  const c = useColors();
  return (
    <View
      accessibilityLabel={accessibilityLabel}
      className={cx('items-center justify-center gap-1 rounded-card bg-soft', className)}
    >
      <Icon name="map-marker-radius" size={36} color={c.brand} />
      <T size="sm" muted>
        {center.lat.toFixed(3)}, {center.lng.toFixed(3)}
        {radiusKm ? ` · ${radiusKm} km` : ''} · {markers.length} pins
      </T>
    </View>
  );
}
