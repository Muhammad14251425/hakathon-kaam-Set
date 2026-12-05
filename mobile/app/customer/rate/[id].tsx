import { router, useLocalSearchParams } from 'expo-router';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Pressable, ScrollView, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { useRate, useRequest } from '@/api/hooks';
import { NEGATIVE_TAGS, POSITIVE_TAGS } from '@/api/types';
import { ErrorState, ListSkeleton } from '@/components/states';
import { Avatar, Button, Chip, cx, Field, Header, Icon, Screen, T } from '@/components/ui';
import { useColors } from '@/theme/tokens';

export default function Rate() {
  const { t } = useTranslation();
  const c = useColors();
  const insets = useSafeAreaInsets();
  const { id } = useLocalSearchParams<{ id: string }>();
  const req = useRequest(id);
  const rate = useRate();
  const [positive, setPositive] = useState<boolean | null>(null);
  const [tags, setTags] = useState<string[]>([]);
  const [comment, setComment] = useState('');

  const r = req.data;
  if (req.isLoading)
    return (
      <Screen>
        <ListSkeleton rows={1} />
      </Screen>
    );
  if (!r)
    return (
      <Screen>
        <ErrorState error={req.error} onRetry={() => void req.refetch()} />
      </Screen>
    );

  const done = r.status === 'rated' || !!r.rating;
  const worker = r.accepted_offer?.worker;
  const tagList = positive === null ? [] : positive ? POSITIVE_TAGS : NEGATIVE_TAGS;

  const choose = (p: boolean) => {
    if (p !== positive) setTags([]);
    setPositive(p);
  };

  const submit = () => {
    if (positive === null) return;
    rate.mutate(
      {
        requestId: r.id,
        input: { is_positive: positive, tags, comment: comment.trim() || undefined },
      },
      { onSuccess: () => router.replace('/customer/home') },
    );
  };

  return (
    <Screen>
      <Header title="" onBack={() => router.back()} />
      <ScrollView contentContainerClassName="items-center gap-6 px-5 pb-8">
        <Avatar name={worker?.name} size={80} />
        <T weight="extrabold" size="2xl" className="text-center" accessibilityRole="header">
          {done ? t('rate.thanks') : t('rate.title')}
        </T>
        {worker?.name ? <T muted>{worker.name}</T> : null}

        {!done ? (
          <>
            <View className="w-full flex-row gap-4" accessibilityRole="radiogroup">
              {([true, false] as const).map((p) => {
                const sel = positive === p;
                const color = p ? c.good : c.bad;
                return (
                  <Pressable
                    key={String(p)}
                    accessibilityRole="radio"
                    accessibilityState={{ checked: sel }}
                    accessibilityLabel={p ? t('rate.good') : t('rate.bad')}
                    onPress={() => choose(p)}
                    className={cx(
                      'flex-1 items-center gap-2 rounded-card border-2 py-6',
                      sel ? '' : 'border-line',
                    )}
                    style={sel ? { borderColor: color, backgroundColor: `${color}1A` } : undefined}
                  >
                    <Icon
                      name={p ? 'thumb-up' : 'thumb-down'}
                      size={56}
                      color={sel ? color : c.muted}
                    />
                    <T weight="bold" size="lg" style={sel ? { color } : undefined}>
                      {p ? t('rate.good') : t('rate.bad')}
                    </T>
                  </Pressable>
                );
              })}
            </View>

            {positive !== null ? (
              <View className="w-full gap-3">
                <T weight="bold" size="lg">
                  {positive ? t('rate.tagsTitleGood') : t('rate.tagsTitleBad')}
                </T>
                <View className="flex-row flex-wrap gap-2">
                  {tagList.map((tag) => (
                    <Chip
                      key={tag}
                      label={t(`tags.${tag}`)}
                      selected={tags.includes(tag)}
                      onPress={() =>
                        setTags((all) =>
                          all.includes(tag) ? all.filter((x) => x !== tag) : [...all, tag],
                        )
                      }
                    />
                  ))}
                </View>
                <Field
                  label={t('rate.comment')}
                  value={comment}
                  onChangeText={setComment}
                  multiline
                  maxLength={500}
                />
              </View>
            ) : null}
          </>
        ) : null}
        {rate.isError ? <T className="text-bad">{rate.error.message}</T> : null}
      </ScrollView>
      <View className="px-5" style={{ paddingBottom: insets.bottom + 12 }}>
        {done ? (
          <Button title={t('common.continue')} onPress={() => router.replace('/customer/home')} />
        ) : (
          <Button
            title={t('rate.submit')}
            onPress={submit}
            disabled={positive === null}
            loading={rate.isPending}
          />
        )}
      </View>
    </Screen>
  );
}
