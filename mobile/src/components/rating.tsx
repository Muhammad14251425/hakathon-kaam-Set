import { useTranslation } from 'react-i18next';
import { View } from 'react-native';

import { useColors } from '@/theme/tokens';
import { Icon, T } from './ui';

/** 👍 12  👎 1  [=====---] 92% */
export function ThumbsBar({
  up,
  down,
  pct: rawPct,
}: {
  up: number;
  down: number;
  pct: number | null;
}) {
  const pct = rawPct === null ? null : Math.round(rawPct);
  const { t } = useTranslation();
  const c = useColors();
  const label = `${up} thumbs up, ${down} thumbs down${pct === null ? '' : `, ${pct}% positive`}`;
  return (
    <View className="flex-row items-center gap-3" accessible accessibilityLabel={label}>
      <View className="flex-row items-center gap-1">
        <Icon name="thumb-up" size={16} color={c.good} />
        <T weight="bold" size="sm" className="text-good">
          {up}
        </T>
      </View>
      <View className="flex-row items-center gap-1">
        <Icon name="thumb-down" size={16} color={c.bad} />
        <T weight="bold" size="sm" className="text-bad">
          {down}
        </T>
      </View>
      {pct === null ? (
        <View className="rounded-full bg-teal/10 px-2 py-0.5">
          <T size="xs" weight="bold" className="text-teal">
            {t('finding.newRating')}
          </T>
        </View>
      ) : (
        <View className="flex-1 flex-row items-center gap-2">
          <View className="h-1.5 flex-1 overflow-hidden rounded-full bg-bad/25">
            <View className="h-full rounded-full bg-good" style={{ width: `${pct}%` }} />
          </View>
          <T weight="bold" size="sm">
            {pct}%
          </T>
        </View>
      )}
    </View>
  );
}

export function StatBox({
  icon,
  value,
  label,
  color,
}: {
  icon: Parameters<typeof Icon>[0]['name'];
  value: string | number;
  label: string;
  color?: string;
}) {
  return (
    <View
      className="flex-1 items-center gap-1 rounded-card bg-soft py-3"
      accessible
      accessibilityLabel={`${label}: ${value}`}
    >
      <Icon name={icon} size={20} color={color} />
      <T weight="extrabold" size="xl">
        {value}
      </T>
      <T size="xs" muted>
        {label}
      </T>
    </View>
  );
}
