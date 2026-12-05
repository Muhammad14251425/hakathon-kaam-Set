import { useTranslation } from 'react-i18next';
import { Linking, View } from 'react-native';

import { ApiError } from '@/api/client';
import { useIsOnline } from '@/lib/network';
import { Button, Icon, Skeleton, T, type IconName } from './ui';
import { useColors } from '@/theme/tokens';

export function EmptyState({
  icon,
  title,
  sub,
  action,
}: {
  icon: IconName;
  title: string;
  sub?: string;
  action?: { label: string; onPress: () => void };
}) {
  const c = useColors();
  return (
    <View className="items-center gap-3 px-8 py-12">
      <View className="h-20 w-20 items-center justify-center rounded-full bg-soft">
        <Icon name={icon} size={40} color={c.muted} />
      </View>
      <T weight="bold" size="lg" className="text-center">
        {title}
      </T>
      {sub ? (
        <T muted className="text-center">
          {sub}
        </T>
      ) : null}
      {action ? (
        <Button title={action.label} onPress={action.onPress} variant="secondary" size="md" />
      ) : null}
    </View>
  );
}

export function ErrorState({ error, onRetry }: { error?: unknown; onRetry?: () => void }) {
  const { t } = useTranslation();
  const c = useColors();
  const message =
    error instanceof ApiError && error.code !== 'NETWORK' ? error.message : t('common.error');
  return (
    <View className="items-center gap-3 px-8 py-12">
      <Icon name="alert-circle-outline" size={44} color={c.bad} />
      <T weight="semibold" className="text-center">
        {message}
      </T>
      {onRetry ? (
        <Button
          title={t('common.retry')}
          onPress={onRetry}
          variant="secondary"
          size="md"
          icon="refresh"
        />
      ) : null}
    </View>
  );
}

export function OfflineBanner() {
  const online = useIsOnline();
  const { t } = useTranslation();
  if (online) return null;
  return (
    <View
      accessibilityRole="alert"
      accessibilityLiveRegion="polite"
      className="flex-row items-center gap-2 bg-ink px-4 py-2"
    >
      <Icon name="wifi-off" size={18} color="#FFFFFF" />
      <T size="sm" weight="semibold" className="text-bg">
        {t('common.offline')}
      </T>
    </View>
  );
}

export function PermissionDenied({ message, icon }: { message: string; icon: IconName }) {
  const { t } = useTranslation();
  const c = useColors();
  return (
    <View className="items-center gap-3 rounded-card border border-line bg-soft p-5">
      <Icon name={icon} size={36} color={c.brand} />
      <T weight="semibold" className="text-center">
        {message}
      </T>
      <Button
        title={t('common.openSettings')}
        onPress={() => void Linking.openSettings()}
        variant="secondary"
        size="md"
        icon="cog-outline"
      />
    </View>
  );
}

export function ListSkeleton({ rows = 3 }: { rows?: number }) {
  return (
    <View className="gap-3 p-4" accessibilityLabel="Loading" accessibilityRole="progressbar">
      {Array.from({ length: rows }, (_, i) => (
        <View key={i} className="gap-3 rounded-card border border-line p-4">
          <View className="flex-row items-center gap-3">
            <Skeleton className="h-12 w-12 rounded-full" />
            <View className="flex-1 gap-2">
              <Skeleton className="h-4 w-2/3" />
              <Skeleton className="h-3 w-1/3" />
            </View>
          </View>
          <Skeleton className="h-10 w-full" />
        </View>
      ))}
    </View>
  );
}
