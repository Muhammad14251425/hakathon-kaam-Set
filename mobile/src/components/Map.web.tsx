import type { MapProps } from './Map';
import { MapFallback } from './MapFallback';

export type { MapMarker, MapProps } from './Map';

/** react-native-maps has no web support. */
export function Map(props: MapProps) {
  return <MapFallback {...props} />;
}
