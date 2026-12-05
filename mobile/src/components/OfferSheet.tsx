import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { KeyboardAvoidingView, Modal, Platform, Pressable, ScrollView, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { useSendOffer, useWithdrawOffer } from '@/api/hooks';
import type { FeedItem } from '@/api/types';
import { guessContentType, uploadFile } from '@/api/upload';
import { rs } from '@/lib/format';
import { tierMidpoint, tierText } from './IntakeSummary';
import { Button, Chip, Field, T } from './ui';
import { VoiceRecorder } from './voice';

const ETAS = [
  { min: 15, key: 'common.minutes', n: 15 },
  { min: 30, key: 'common.minutes', n: 30 },
  { min: 60, key: 'common.hours', n: 1 },
  { min: 1440, key: 'common.tomorrow', n: 0 },
] as const;

export function OfferSheet({ item, onClose }: { item: FeedItem | null; onClose: () => void }) {
  return (
    <Modal visible={!!item} transparent animationType="slide" onRequestClose={onClose}>
      {/* Keyed by request so the form starts fresh for each card. */}
      {item ? <OfferForm key={item.id} item={item} onClose={onClose} /> : null}
    </Modal>
  );
}

function initialPrice(item: FeedItem): string {
  if (item.my_offer?.status === 'active') return String(item.my_offer.price_pkr);
  if (item.ai_intake) return String(tierMidpoint(item.ai_intake.price_tier) ?? '');
  const est = item.ai_estimate;
  // Middle of the AI range, rounded to Rs 50.
  const mid = est ? Math.round((est.price_min_pkr + est.price_max_pkr) / 2 / 50) * 50 : 0;
  return mid ? String(mid) : '';
}

function OfferForm({ item, onClose }: { item: FeedItem; onClose: () => void }) {
  const { t } = useTranslation();
  const insets = useSafeAreaInsets();
  const send = useSendOffer();
  const withdraw = useWithdrawOffer();
  const existing = item.my_offer?.status === 'active' ? item.my_offer : null;
  const est = item.ai_estimate;
  const [price, setPrice] = useState(() => initialPrice(item));
  const [eta, setEta] = useState(existing?.eta_minutes ?? 30);
  const [note, setNote] = useState(existing?.note ?? '');
  const [voiceUri, setVoiceUri] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [uploading, setUploading] = useState(false);

  async function submit() {
    const p = Number(price);
    if (!Number.isInteger(p) || p < 100 || p > 500000) {
      setError(t('worker.price'));
      return;
    }
    setError(null);
    try {
      let voice_key: string | undefined;
      if (voiceUri) {
        setUploading(true);
        voice_key = await uploadFile(voiceUri, 'voice', guessContentType(voiceUri, 'audio/mp4'));
      }
      await send.mutateAsync({
        requestId: item.id,
        offerId: existing?.id,
        input: { price_pkr: p, eta_minutes: eta, note: note.trim() || undefined, voice_key },
      });
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : t('common.error'));
    } finally {
      setUploading(false);
    }
  }

  return (
    <View className="flex-1">
      <Pressable
        className="flex-1 bg-black/40"
        onPress={onClose}
        accessibilityLabel={t('common.cancel')}
      />
      <KeyboardAvoidingView behavior={Platform.OS === 'ios' ? 'padding' : undefined}>
        <View
          className="max-h-[85%] rounded-t-3xl bg-bg"
          style={{ paddingBottom: insets.bottom + 12 }}
        >
          <View className="items-center py-3">
            <View className="h-1.5 w-12 rounded-full bg-line" />
          </View>
          <ScrollView
            contentContainerClassName="gap-5 px-5 pb-4"
            keyboardShouldPersistTaps="handled"
          >
            <T weight="extrabold" size="2xl" accessibilityRole="header">
              {t('worker.offerTitle')}
            </T>
            <Field
              label={t('worker.price')}
              keyboardType="number-pad"
              value={price}
              onChangeText={(v) => setPrice(v.replace(/\D/g, ''))}
              maxLength={6}
              hint={
                item.ai_intake
                  ? t('worker.priceHintTier', {
                      level: item.ai_intake.price_tier.level,
                      price: tierText(t, item.ai_intake.price_tier),
                    })
                  : est
                    ? t('worker.priceHint', {
                        min: rs(est.price_min_pkr),
                        max: rs(est.price_max_pkr),
                      })
                    : undefined
              }
              error={error ?? undefined}
            />
            <View className="gap-2">
              <T weight="semibold" size="sm">
                {t('worker.arrival')}
              </T>
              <View className="flex-row gap-2">
                {ETAS.map((e) => (
                  <Chip
                    key={e.min}
                    className="flex-1 px-2"
                    label={e.n ? t(e.key, { count: e.n }) : t(e.key)}
                    selected={eta === e.min}
                    onPress={() => setEta(e.min)}
                  />
                ))}
              </View>
            </View>
            <View className="gap-2">
              <T weight="semibold" size="sm">
                {t('worker.voiceReply')}
              </T>
              <VoiceRecorder value={voiceUri} onChange={setVoiceUri} />
            </View>
            <Field label={t('worker.note')} value={note} onChangeText={setNote} maxLength={300} />
          </ScrollView>
          <View className="gap-2 px-5">
            <Button
              title={existing ? t('worker.update') : t('worker.send')}
              icon="send"
              onPress={() => void submit()}
              loading={send.isPending || uploading}
            />
            {existing ? (
              <Button
                title={t('worker.withdraw')}
                variant="danger"
                size="md"
                loading={withdraw.isPending}
                onPress={() =>
                  withdraw.mutate(
                    { requestId: item.id, offerId: existing.id },
                    { onSuccess: onClose },
                  )
                }
              />
            ) : null}
          </View>
        </View>
      </KeyboardAvoidingView>
    </View>
  );
}
