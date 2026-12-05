import type { TFunction } from 'i18next';
import { useTranslation } from 'react-i18next';
import { View } from 'react-native';

import type { AiIntake, PriceTier } from '@/api/types';
import { rs } from '@/lib/format';
import { useColors } from '@/theme/tokens';
import { Icon, T } from './ui';

export function tierText(t: TFunction, tier: PriceTier) {
  if (tier.mode === 'request_quote' || tier.price_min === null) return t('ai.requestQuote');
  if (tier.price_max === null || tier.price_max === tier.price_min) {
    return t('ai.around', { amount: rs(tier.price_min) });
  }
  return t('common.rs', { amount: `${rs(tier.price_min)}–${rs(tier.price_max)}` });
}

/** Middle of the tier's range rounded to Rs 50, or null for "request a quote". */
export function tierMidpoint(tier: PriceTier): number | null {
  if (tier.mode !== 'fixed_range' || tier.price_min === null) return null;
  const max = tier.price_max ?? tier.price_min;
  return Math.round((tier.price_min + max) / 2 / 50) * 50;
}

export function SafetyBanner({ note }: { note: string | null }) {
  const { t } = useTranslation();
  const c = useColors();
  return (
    <View
      accessibilityRole="alert"
      className="flex-row gap-2 rounded-btn border border-bad/40 bg-bad/10 p-3"
    >
      <Icon name="alert" size={20} color={c.bad} />
      <T size="sm" weight="semibold" className="flex-1 text-bad">
        {note || t('ai.safetyDefault')}
      </T>
    </View>
  );
}

/**
 * The AI's understanding of the problem.
 * `audience="customer"` shows the summary in the customer's language; `"worker"` shows the technical statement.
 */
export function IntakeSummary({
  intake,
  audience,
}: {
  intake: AiIntake;
  audience: 'customer' | 'worker';
}) {
  const { t } = useTranslation();
  const c = useColors();
  const { problem: p, price_tier: tier } = intake;
  return (
    <View className="gap-3 rounded-card border border-teal/30 bg-teal/5 p-4">
      <View className="flex-row items-center gap-2">
        <Icon name="creation" size={20} color={c.teal} />
        <T weight="bold" className="flex-1 text-teal" numberOfLines={2}>
          {p.title}
        </T>
      </View>
      <T>{audience === 'customer' ? p.customer_facing_summary : p.problem_statement}</T>

      {p.safety_flag === 'warning' ? <SafetyBanner note={p.safety_note} /> : null}

      {audience === 'worker' && p.possible_causes.length ? (
        <View className="gap-1">
          <T size="sm" weight="bold" muted>
            {t('ai.possibleCauses')}
          </T>
          {p.possible_causes.slice(0, 3).map((pc) => (
            <T key={pc.cause} size="sm">
              • {pc.cause}{' '}
              <T size="sm" muted>
                ({t(`ai.likelihood.${pc.likelihood}`)})
              </T>
            </T>
          ))}
        </View>
      ) : null}

      <View className="flex-row gap-3">
        <View className="flex-1 rounded-btn bg-bg p-3">
          <T size="xs" muted>
            {t('ai.level', { level: tier.level })} · {tier.label}
          </T>
          <T weight="extrabold" size="lg">
            {tierText(t, tier)}
          </T>
        </View>
      </View>
      <T size="xs" muted>
        {tier.disclaimer}
      </T>
    </View>
  );
}
