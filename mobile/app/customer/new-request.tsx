import * as ImagePicker from 'expo-image-picker';
import { router, useLocalSearchParams } from 'expo-router';
import { useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Image, KeyboardAvoidingView, Platform, Pressable, ScrollView, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { useCreateRequest, useEstimate, usePreviewCount } from '@/api/hooks';
import {
  TRADE_SLUGS,
  type Estimate,
  type MediaKind,
  type RadiusKm,
  type TradeSlug,
  type WhenSlot,
} from '@/api/types';
import { guessContentType, uploadFile } from '@/api/upload';
import { EstimateCard } from '@/components/EstimateCard';
import { IntakeSummary } from '@/components/IntakeSummary';
import { OfflineBanner, PermissionDenied } from '@/components/states';
import { TradeBadge, tradeIcons } from '@/components/trade';
import {
  Button,
  Chip,
  Field,
  Header,
  Icon,
  IconButton,
  Screen,
  SectionTitle,
  T,
} from '@/components/ui';
import { VoiceRecorder } from '@/components/voice';
import { useCurrentLocation } from '@/lib/location';
import { useIntakeDraft } from '@/store/intake';
import { useColors } from '@/theme/tokens';

type Media = { uri: string; kind: MediaKind; key?: string; failed?: boolean };

const RADII: RadiusKm[] = [1, 3, 5];
const WHENS: WhenSlot[] = ['now', 'this_evening', 'tomorrow'];

export default function NewRequest() {
  const { t } = useTranslation();
  const c = useColors();
  const insets = useSafeAreaInsets();
  const params = useLocalSearchParams<{
    trade?: TradeSlug;
    record?: string;
    mode?: 'ai' | 'manual' | 'intake';
  }>();
  // Intake mode: the AI chat already understood and confirmed the problem; only "where and when" is left.
  const draft = useIntakeDraft();
  const intakeMode = params.mode === 'intake' && !!draft.intake;
  // AI mode (the big "Tap and say" button): voice-first with an AI estimate and detected trade.
  // Manual mode (a trade tile): the customer already chose the worker type; no AI at all.
  const aiMode = params.mode !== 'manual' && params.mode !== 'intake';

  const [voiceUri, setVoiceUri] = useState<string | null>(null);
  // The upload result is tied to the uri it was made for, so a redo never reuses a stale key.
  const [voiceUpload, setVoiceUpload] = useState<{ uri: string; key: string | null } | null>(null);
  const [media, setMedia] = useState<Media[]>([]);
  const [showText, setShowText] = useState(!aiMode);
  const [text, setText] = useState('');
  const intakeTrade =
    intakeMode && draft.intake && draft.intake.problem.category !== 'unsupported'
      ? draft.intake.problem.category
      : null;
  const [chosenTrade, setChosenTrade] = useState<TradeSlug | null>(
    intakeTrade ?? params.trade ?? null,
  );
  const [pickingTrade, setPickingTrade] = useState(false);
  const [estimate, setEstimate] = useState<Estimate | null>(null);
  const [radius, setRadius] = useState<RadiusKm>(3);
  const [when, setWhen] = useState<WhenSlot>('now');
  // null = not edited yet, so the reverse-geocoded value shows through.
  const [addressEdit, setAddress] = useState<string | null>(null);
  const [areaEdit, setArea] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [cameraDenied, setCameraDenied] = useState(false);

  const loc = useCurrentLocation();
  const estimateM = useEstimate();
  const create = useCreateRequest();

  const trade: TradeSlug | null = chosenTrade ?? (aiMode ? estimate?.trade_slug : null) ?? null;
  const preview = usePreviewCount(trade ?? undefined, loc.coords?.lat, loc.coords?.lng);
  const count = preview.data?.counts[String(radius) as '1' | '3' | '5'];

  const address = addressEdit ?? loc.address ?? '';
  const area = areaEdit ?? loc.area ?? '';
  const voiceKey = voiceUpload && voiceUpload.uri === voiceUri ? voiceUpload.key : null;
  const voiceUploading = !!voiceUri && !voiceKey && voiceUpload?.uri === voiceUri;

  function onVoice(uri: string | null) {
    setVoiceUri(uri);
    if (!uri) {
      setVoiceUpload(null);
      return;
    }
    // Upload as soon as it's recorded, so the estimate and send are quick.
    setVoiceUpload({ uri, key: null });
    uploadFile(uri, 'voice', guessContentType(uri, 'audio/mp4'))
      .then((key) => setVoiceUpload((cur) => (cur?.uri === uri ? { uri, key } : cur)))
      .catch(() => {
        setVoiceUpload((cur) => (cur?.uri === uri ? null : cur));
        setError(t('common.error'));
      });
  }

  const mediaKeys = useMemo(() => media.flatMap((m) => (m.key ? [m.key] : [])), [media]);
  const hasInput = intakeMode || !!voiceKey || text.trim().length > 2 || mediaKeys.length > 0;

  // Re-estimate when the inputs settle.
  const debounce = useRef<ReturnType<typeof setTimeout> | null>(null);
  useEffect(() => {
    if (debounce.current) clearTimeout(debounce.current);
    if (!aiMode || (!hasInput && !chosenTrade)) return;
    debounce.current = setTimeout(() => {
      estimateM.mutate(
        {
          trade_hint: chosenTrade ?? undefined,
          text: text.trim() || undefined,
          voice_key: voiceKey ?? undefined,
          media_keys: mediaKeys,
        },
        { onSuccess: setEstimate },
      );
    }, 600);
    return () => {
      if (debounce.current) clearTimeout(debounce.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [voiceKey, text, mediaKeys.join(), chosenTrade]);

  async function addMedia(source: 'camera' | 'library') {
    const perm =
      source === 'camera'
        ? await ImagePicker.requestCameraPermissionsAsync()
        : await ImagePicker.requestMediaLibraryPermissionsAsync();
    if (!perm.granted) {
      setCameraDenied(true);
      return;
    }
    setCameraDenied(false);
    const opts: ImagePicker.ImagePickerOptions = {
      mediaTypes: ['images', 'videos'],
      quality: 0.6,
      videoMaxDuration: 30,
    };
    const res =
      source === 'camera'
        ? await ImagePicker.launchCameraAsync(opts)
        : await ImagePicker.launchImageLibraryAsync({
            ...opts,
            allowsMultipleSelection: true,
            selectionLimit: 4,
          });
    if (res.canceled) return;
    for (const a of res.assets.slice(0, 4 - media.length)) {
      const kind: MediaKind = a.type === 'video' ? 'video' : 'image';
      const item: Media = { uri: a.uri, kind };
      setMedia((m) => [...m, item]);
      uploadFile(
        a.uri,
        kind,
        a.mimeType ?? guessContentType(a.uri, kind === 'video' ? 'video/mp4' : 'image/jpeg'),
      )
        .then((key) => setMedia((m) => m.map((x) => (x.uri === a.uri ? { ...x, key } : x))))
        .catch(() => setMedia((m) => m.map((x) => (x.uri === a.uri ? { ...x, failed: true } : x))));
    }
  }

  const uploading = voiceUploading || media.some((m) => !m.key && !m.failed);

  async function send() {
    setError(null);
    if (!hasInput) return setError(t('newRequest.needSomething'));
    if (!trade) return setPickingTrade(true);
    if (!loc.coords) return void loc.locate();
    if (!address.trim() || !area.trim()) return setError(t('newRequest.addressPlaceholder'));
    try {
      const req = await create.mutateAsync({
        trade_slug: trade,
        description: intakeMode
          ? draft.intake?.problem.title
          : text.trim() || (aiMode ? estimate?.issue : undefined) || undefined,
        voice_key: (intakeMode ? draft.voiceKey : voiceKey) ?? undefined,
        media_keys: intakeMode ? draft.imageKeys : mediaKeys,
        ai_intake: intakeMode ? (draft.intake ?? undefined) : undefined,
        lat: loc.coords.lat,
        lng: loc.coords.lng,
        address_text: address.trim(),
        area_name: area.trim(),
        search_radius_km: radius,
        when_slot: when,
        ai_estimate: aiMode && estimate && estimate.trade_slug === trade ? estimate : undefined,
      });
      if (intakeMode) {
        draft.clear();
        router.dismissTo('/customer/home');
        router.push({ pathname: '/customer/finding', params: { id: req.id } });
      } else {
        router.replace({ pathname: '/customer/finding', params: { id: req.id } });
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : t('common.error'));
    }
  }

  const tradePicker = (
    <View className="flex-row flex-wrap gap-2">
      {TRADE_SLUGS.map((s) => (
        <Chip
          key={s}
          label={t(`trades.${s}`)}
          icon={tradeIcons[s]}
          selected={trade === s}
          onPress={() => {
            setChosenTrade(s);
            setPickingTrade(false);
          }}
        />
      ))}
    </View>
  );

  const sendLabel =
    trade && count !== undefined && count > 0
      ? t('newRequest.send', { count, trade: t(`tradesPlural.${trade}`) })
      : t('newRequest.sendNone');

  return (
    <Screen>
      <OfflineBanner />
      <Header
        title={
          intakeMode
            ? t('ai.whereWhen')
            : !aiMode && trade
              ? t('newRequest.manualTitle', { trade: t(`trades.${trade}`) })
              : t('newRequest.title')
        }
        onBack={() => router.back()}
      />
      <KeyboardAvoidingView
        behavior={Platform.OS === 'ios' ? 'padding' : undefined}
        className="flex-1"
      >
        <ScrollView contentContainerClassName="gap-6 px-5 pb-8" keyboardShouldPersistTaps="handled">
          {intakeMode && draft.intake ? (
            <IntakeSummary intake={draft.intake} audience="customer" />
          ) : null}
          {!aiMode && !intakeMode && trade ? (
            <TradeCard trade={trade} onChange={() => setPickingTrade((p) => !p)} />
          ) : null}
          {!aiMode && pickingTrade ? tradePicker : null}

          <View className={intakeMode ? 'hidden' : 'gap-3'}>
            {!aiMode ? <T muted>{t('newRequest.manualHint')}</T> : null}
            <VoiceRecorder
              value={voiceUri}
              onChange={onVoice}
              autoStart={aiMode && params.record === '1'}
            />
            {voiceUri && voiceUploading ? (
              <T size="sm" muted>
                {t('newRequest.uploading')}
              </T>
            ) : null}

            <View className="flex-row gap-3">
              <Button
                className="flex-1"
                variant="secondary"
                size="md"
                icon="camera-outline"
                title={t('newRequest.addMedia')}
                onPress={() => void addMedia('camera')}
                disabled={media.length >= 4}
              />
              <IconButton
                icon="image-multiple-outline"
                label="Choose from gallery"
                onPress={() => void addMedia('library')}
              />
              <Button
                className="flex-1"
                variant="secondary"
                size="md"
                icon="keyboard-outline"
                title={t('newRequest.typeInstead')}
                onPress={() => setShowText((s) => !s)}
              />
            </View>
            {cameraDenied ? (
              <PermissionDenied message={t('permission.camera')} icon="camera-off" />
            ) : null}

            {media.length ? (
              <ScrollView horizontal contentContainerClassName="gap-2">
                {media.map((m) => (
                  <View key={m.uri} className="h-20 w-20 overflow-hidden rounded-btn bg-soft">
                    {m.kind === 'image' ? (
                      <Image
                        source={{ uri: m.uri }}
                        className="h-full w-full"
                        accessibilityLabel="Photo"
                      />
                    ) : (
                      <View className="flex-1 items-center justify-center">
                        <Icon name="video" size={28} color={c.muted} />
                      </View>
                    )}
                    <Pressable
                      accessibilityRole="button"
                      accessibilityLabel="Remove"
                      onPress={() => setMedia((all) => all.filter((x) => x.uri !== m.uri))}
                      className="absolute right-0 top-0 h-7 w-7 items-center justify-center rounded-bl-btn bg-ink/70"
                    >
                      <Icon name="close" size={16} color="#FFFFFF" />
                    </Pressable>
                    {!m.key ? (
                      <View className="absolute bottom-0 left-0 right-0 bg-ink/60 py-0.5">
                        <T
                          size="xs"
                          className={m.failed ? 'text-center text-bad' : 'text-center text-white'}
                        >
                          {m.failed ? '!' : '…'}
                        </T>
                      </View>
                    ) : null}
                  </View>
                ))}
              </ScrollView>
            ) : null}

            {showText ? (
              <Field
                label={t('newRequest.describe')}
                placeholder={t('newRequest.describePlaceholder')}
                value={text}
                onChangeText={setText}
                multiline
                maxLength={500}
                autoFocus
              />
            ) : null}
          </View>

          {aiMode ? (
            <EstimateCard
              estimate={estimate}
              loading={estimateM.isPending}
              trade={trade}
              onChangeTrade={() => setPickingTrade((p) => !p)}
            />
          ) : null}
          {aiMode && pickingTrade ? tradePicker : null}

          <View>
            <SectionTitle>{t('newRequest.radius')}</SectionTitle>
            <View className="flex-row gap-2">
              {RADII.map((r) => {
                const n = preview.data?.counts[String(r) as '1' | '3' | '5'];
                return (
                  <Chip
                    key={r}
                    className="flex-1 py-1"
                    label={t('common.km', { km: r })}
                    sub={n !== undefined ? t('newRequest.onlineCount', { count: n }) : undefined}
                    selected={radius === r}
                    onPress={() => setRadius(r)}
                  />
                );
              })}
            </View>
          </View>

          <View>
            <SectionTitle>{t('newRequest.when')}</SectionTitle>
            <View className="flex-row gap-2">
              {WHENS.map((w) => (
                <Chip
                  key={w}
                  className="flex-1"
                  label={t(`when.${w}`)}
                  selected={when === w}
                  onPress={() => setWhen(w)}
                />
              ))}
            </View>
          </View>

          <View className="gap-3">
            <SectionTitle className="mb-0">{t('newRequest.address')}</SectionTitle>
            {loc.perm === 'denied' ? (
              <PermissionDenied message={t('permission.location')} icon="map-marker-off" />
            ) : null}
            <Field
              label={t('newRequest.areaName')}
              placeholder={t('newRequest.areaPlaceholder')}
              value={area}
              onChangeText={setArea}
              maxLength={120}
            />
            <Field
              label={t('newRequest.address')}
              placeholder={t('newRequest.addressPlaceholder')}
              value={address}
              onChangeText={setAddress}
              hint={t('newRequest.addressHint')}
              maxLength={300}
            />
          </View>

          {error ? (
            <T className="text-bad" accessibilityRole="alert">
              {error}
            </T>
          ) : null}
        </ScrollView>

        <View
          className="border-t border-line bg-bg px-5 pt-3"
          style={{ paddingBottom: insets.bottom + 12 }}
        >
          <Button
            title={sendLabel}
            icon="send"
            onPress={() => void send()}
            loading={create.isPending}
            disabled={uploading || !hasInput}
          />
        </View>
      </KeyboardAvoidingView>
    </Screen>
  );
}

/** Manual mode header card: the worker type the customer picked, with a way to change it. */
function TradeCard({ trade, onChange }: { trade: TradeSlug; onChange: () => void }) {
  const { t } = useTranslation();
  return (
    <View className="flex-row items-center gap-3 rounded-card border border-line bg-soft p-4">
      <TradeBadge slug={trade} />
      <View className="flex-1">
        <T size="xs" muted>
          {t('newRequest.detectedTrade')}
        </T>
        <T weight="bold" size="lg">
          {t(`trades.${trade}`)}
        </T>
      </View>
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={`${t('common.change')} ${t('newRequest.detectedTrade')}`}
        onPress={onChange}
        className="min-h-[44px] justify-center px-2"
      >
        <T weight="bold" className="text-brand">
          {t('common.change')}
        </T>
      </Pressable>
    </View>
  );
}
