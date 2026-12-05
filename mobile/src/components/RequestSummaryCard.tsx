import { router } from 'expo-router';
import { useTranslation } from 'react-i18next';
import { View } from 'react-native';

import type { RequestStatus, RequestSummary } from '@/api/types';
import { rs, timeAgo } from '@/lib/format';
import { TradeBadge } from './trade';
import { Card, cx, T } from './ui';

const statusTone: Record<RequestStatus, string> = {
  open: 'bg-brand/10 text-brand',
  receiving_offers: 'bg-brand/10 text-brand',
  accepted: 'bg-teal/10 text-teal',
  in_progress: 'bg-teal/10 text-teal',
  completed: 'bg-good/10 text-good',
  rated: 'bg-soft text-muted',
  expired: 'bg-soft text-muted',
  cancelled: 'bg-soft text-muted',
};

export function StatusPill({ status }: { status: RequestStatus }) {
  const { t } = useTranslation();
  const [bg, fg] = statusTone[status].split(' ');
  return (
    <View className={cx('self-start rounded-full px-3 py-1', bg)}>
      <T size="xs" weight="bold" className={fg}>
        {t(`status.${status}`)}
      </T>
    </View>
  );
}

/** Where tapping a customer's request should go, given its status. */
export function openCustomerRequest(id: string, status: RequestStatus) {
  if (status === 'open' || status === 'receiving_offers') {
    router.push({ pathname: '/customer/finding', params: { id } });
  } else if (status === 'completed') {
    router.push({ pathname: '/customer/rate/[id]', params: { id } });
  } else if (status === 'expired' || status === 'cancelled') {
    router.push({ pathname: '/customer/finding', params: { id } });
  } else {
    router.push({ pathname: '/customer/job/[id]', params: { id } });
  }
}

export function RequestSummaryCard({ r }: { r: RequestSummary }) {
  const { t } = useTranslation();
  return (
    <Card
      onPress={() => openCustomerRequest(r.id, r.status)}
      accessibilityLabel={`${t(`trades.${r.trade_slug}`)}, ${t(`status.${r.status}`)}`}
      className="gap-3"
    >
      <View className="flex-row items-center gap-3">
        <TradeBadge slug={r.trade_slug} />
        <View className="flex-1">
          <T weight="bold" numberOfLines={1}>
            {r.description || t(`trades.${r.trade_slug}`)}
          </T>
          <T size="sm" muted numberOfLines={1}>
            {r.area_name} · {timeAgo(t, r.created_at)}
          </T>
        </View>
      </View>
      <View className="flex-row items-center justify-between">
        <StatusPill status={r.status} />
        {r.accepted_price_pkr !== null ? (
          <T weight="bold">
            {t('common.rs', { amount: rs(r.accepted_price_pkr) })}
            {r.worker_name ? ` · ${r.worker_name}` : ''}
          </T>
        ) : r.offer_count > 0 ? (
          <T weight="semibold" className="text-brand">
            {t('finding.offersSoFar', { count: r.offer_count })}
          </T>
        ) : null}
      </View>
    </Card>
  );
}
