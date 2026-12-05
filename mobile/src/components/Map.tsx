import { isRunningInExpoGo } from 'expo';
import Constants from 'expo-constants';
import { useEffect, useRef } from 'react';
import { Platform, View } from 'react-native';
import MapView, { Circle, Marker, Polyline, PROVIDER_GOOGLE } from 'react-native-maps';

import type { Coords } from '@/lib/location';
import { brand } from '@/theme/tokens';
import { MapFallback } from './MapFallback';
import { cx } from './ui';

export type MapMarker = Coords & {
  id: string;
  kind: 'me' | 'worker' | 'job' | 'dot';
  title?: string;
};

export type MapProps = {
  center: Coords;
  radiusKm?: number;
  markers?: MapMarker[];
  /** Draws a straight line between the first two points (worker → customer). */
  route?: [Coords, Coords];
  onPress?: (c: Coords) => void;
  className?: string;
  accessibilityLabel?: string;
};

const markerColor = {
  me: brand.brand,
  job: brand.brand,
  worker: brand.teal,
  dot: brand.teal,
} as const;

/**
 * Android needs a Google Maps key in release builds (Expo Go brings its own). Without one the
 * native map crashes, so fall back to a placeholder.
 */
const mapsAvailable =
  Platform.OS !== 'android' ||
  isRunningInExpoGo() ||
  Constants.expoConfig?.extra?.googleMapsAndroid === true;

function delta(radiusKm?: number) {
  // ~111 km per degree; leave margin around the ring.
  const d = ((radiusKm ?? 1.5) * 2.6) / 111;
  return { latitudeDelta: d, longitudeDelta: d };
}

export function Map(props: MapProps) {
  return mapsAvailable ? <NativeMap {...props} /> : <MapFallback {...props} />;
}

function NativeMap({
  center,
  radiusKm,
  markers = [],
  route,
  onPress,
  className,
  accessibilityLabel,
}: MapProps) {
  const ref = useRef<MapView>(null);

  useEffect(() => {
    ref.current?.animateToRegion(
      { latitude: center.lat, longitude: center.lng, ...delta(radiusKm) },
      400,
    );
  }, [center.lat, center.lng, radiusKm]);

  return (
    <View
      className={cx('overflow-hidden rounded-card', className)}
      accessible={!!accessibilityLabel}
      accessibilityLabel={accessibilityLabel}
    >
      <MapView
        ref={ref}
        style={{ flex: 1 }}
        provider={Platform.OS === 'android' ? PROVIDER_GOOGLE : undefined}
        initialRegion={{ latitude: center.lat, longitude: center.lng, ...delta(radiusKm) }}
        onPress={(e) =>
          onPress?.({
            lat: e.nativeEvent.coordinate.latitude,
            lng: e.nativeEvent.coordinate.longitude,
          })
        }
        toolbarEnabled={false}
        showsCompass={false}
      >
        {radiusKm ? (
          <Circle
            center={{ latitude: center.lat, longitude: center.lng }}
            radius={radiusKm * 1000}
            strokeColor={brand.brand}
            strokeWidth={2}
            fillColor="rgba(242,92,5,0.08)"
          />
        ) : null}
        {route ? (
          <Polyline
            coordinates={route.map((p) => ({ latitude: p.lat, longitude: p.lng }))}
            strokeColor={brand.teal}
            strokeWidth={4}
            lineDashPattern={[8, 6]}
          />
        ) : null}
        {markers.map((m) =>
          m.kind === 'dot' ? (
            <Circle
              key={m.id}
              center={{ latitude: m.lat, longitude: m.lng }}
              radius={60}
              strokeColor="#FFFFFF"
              strokeWidth={2}
              fillColor={brand.teal}
            />
          ) : (
            <Marker
              key={m.id}
              coordinate={{ latitude: m.lat, longitude: m.lng }}
              title={m.title}
              pinColor={markerColor[m.kind]}
            />
          ),
        )}
      </MapView>
    </View>
  );
}
