import * as ImagePicker from 'expo-image-picker';
import { router } from 'expo-router';
import { useRef, useState, type ComponentRef } from 'react';
import { useTranslation } from 'react-i18next';
import {
  ActivityIndicator,
  Image,
  KeyboardAvoidingView,
  Platform,
  Pressable,
  ScrollView,
  TextInput,
  View,
} from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { useAiConfirm, useAiIntake } from '@/api/hooks';
import type { IntakeTurn, MediaRef, PriceTier, Problem } from '@/api/types';
import { guessContentType, uploadFile } from '@/api/upload';
import { IntakeSummary } from '@/components/IntakeSummary';
import { OfflineBanner, PermissionDenied } from '@/components/states';
import { Button, Chip, cx, Field, Header, Icon, IconButton, Screen, T } from '@/components/ui';
import { VoiceRecorder } from '@/components/voice';
import { useIntakeDraft } from '@/store/intake';
import { useColors } from '@/theme/tokens';

type Bubble = {
  id: string;
  role: 'customer' | 'assistant';
  text?: string | null;
  transcript?: string | null;
  voice?: boolean;
  images?: string[];
  quickReplies?: string[];
  suggestImage?: boolean;
  error?: boolean;
};

type PendingImage = { uri: string; key?: string; failed?: boolean };
type NewTurn = { text: string | null; voiceUri: string | null; images: PendingImage[] };

let seq = 0;
const nextId = () => `m${++seq}`;

export default function AiIntake() {
  const { t } = useTranslation();
  const c = useColors();
  const insets = useSafeAreaInsets();
  const intake = useAiIntake();
  const confirm = useAiConfirm();
  const setDraft = useIntakeDraft((s) => s.set);
  const scroll = useRef<ComponentRef<typeof ScrollView>>(null);

  const [bubbles, setBubbles] = useState<Bubble[]>([
    { id: nextId(), role: 'assistant', text: t('ai.welcome') },
  ]);
  const [history, setHistory] = useState<IntakeTurn[]>([]);
  const [rounds, setRounds] = useState(0);
  const [images, setImages] = useState<PendingImage[]>([]);
  const [text, setText] = useState('');
  const [cameraDenied, setCameraDenied] = useState(false);
  const [lastTurn, setLastTurn] = useState<NewTurn | null>(null);
  // Every voice note / image the customer sent; the first voice note and all images go with the request.
  const [voiceKeys, setVoiceKeys] = useState<string[]>([]);
  const [imageKeys, setImageKeys] = useState<string[]>([]);
  // Confirmation step
  const [result, setResult] = useState<{ problem: Problem; tier: PriceTier } | null>(null);
  const [explanation, setExplanation] = useState<string | null>(null);
  const [editMode, setEditMode] = useState<'edit' | 'disagree_level' | null>(null);
  const [editText, setEditText] = useState('');

  const started = bubbles.length > 1;
  const busy = intake.isPending;
  const scrollDown = () => setTimeout(() => scroll.current?.scrollToEnd({ animated: true }), 50);

  function addBubble(b: Omit<Bubble, 'id'>): string {
    const id = nextId();
    setBubbles((all) => [...all, { ...b, id }]);
    scrollDown();
    return id;
  }

  async function pickImage(source: 'camera' | 'library') {
    const perm =
      source === 'camera'
        ? await ImagePicker.requestCameraPermissionsAsync()
        : await ImagePicker.requestMediaLibraryPermissionsAsync();
    if (!perm.granted) {
      setCameraDenied(true);
      return;
    }
    setCameraDenied(false);
    const opts: ImagePicker.ImagePickerOptions = { mediaTypes: ['images'], quality: 0.6 };
    const res =
      source === 'camera'
        ? await ImagePicker.launchCameraAsync(opts)
        : await ImagePicker.launchImageLibraryAsync({
            ...opts,
            allowsMultipleSelection: true,
            selectionLimit: 3,
          });
    if (res.canceled) return;
    for (const a of res.assets.slice(0, 3 - images.length)) {
      setImages((all) => [...all, { uri: a.uri }]);
      uploadFile(a.uri, 'image', a.mimeType ?? guessContentType(a.uri, 'image/jpeg'))
        .then((key) => setImages((all) => all.map((x) => (x.uri === a.uri ? { ...x, key } : x))))
        .catch(() =>
          setImages((all) => all.map((x) => (x.uri === a.uri ? { ...x, failed: true } : x))),
        );
    }
  }

  async function sendTurn(turn: NewTurn, retry = false) {
    if (busy) return;
    const imgs = turn.images.filter((i) => i.key);
    if (!turn.text && !turn.voiceUri && !imgs.length) return;
    setLastTurn(turn);
    setBubbles((all) => all.filter((b) => !b.error));

    const bubbleId = retry
      ? null
      : addBubble({
          role: 'customer',
          text: turn.text,
          voice: !!turn.voiceUri,
          images: imgs.map((i) => i.uri),
        });
    setText('');
    setImages([]);

    try {
      let voiceKey: string | null = null;
      if (turn.voiceUri) {
        voiceKey = await uploadFile(
          turn.voiceUri,
          'voice',
          guessContentType(turn.voiceUri, 'audio/mp4'),
        );
      }
      const imageKeysTurn = imgs.map((i) => i.key as string);
      const res = await intake.mutateAsync({
        category_hint: null,
        history,
        new_turn: { text: turn.text, image_keys: imageKeysTurn, voice_key: voiceKey },
        clarification_rounds_used: rounds,
      });

      if (voiceKey) setVoiceKeys((k) => [...k, voiceKey as string]);
      if (imageKeysTurn.length) setImageKeys((k) => [...k, ...imageKeysTurn]);
      if (bubbleId && res.transcript) {
        setBubbles((all) =>
          all.map((b) => (b.id === bubbleId ? { ...b, transcript: res.transcript } : b)),
        );
      }

      const media: MediaRef[] = [
        ...(voiceKey ? [{ type: 'audio' as const, key: voiceKey }] : []),
        ...imageKeysTurn.map((key) => ({ type: 'image' as const, key })),
      ];
      const customerTurn: IntakeTurn = {
        role: 'customer',
        text: [turn.text, res.transcript].filter(Boolean).join('\n') || null,
        media,
      };

      if (res.status === 'needs_clarification') {
        setHistory((h) => [
          ...h,
          customerTurn,
          { role: 'assistant', text: res.question, media: [] },
        ]);
        setRounds((r) => r + 1);
        addBubble({
          role: 'assistant',
          text: res.question,
          quickReplies: res.quick_replies,
          suggestImage: res.suggest_image,
        });
      } else {
        setHistory((h) => [
          ...h,
          customerTurn,
          { role: 'assistant', text: res.problem.customer_facing_summary, media: [] },
        ]);
        setResult({ problem: res.problem, tier: res.price_tier });
        setExplanation(null);
        addBubble({ role: 'assistant', text: t('ai.understood') });
      }
    } catch {
      addBubble({ role: 'assistant', text: t('ai.failed'), error: true });
    }
  }

  async function onConfirm(action: 'agree' | 'edit' | 'disagree_level') {
    if (!result) return;
    try {
      const res = await confirm.mutateAsync({
        problem: result.problem,
        customer_action: action,
        edited_text: action === 'edit' ? editText.trim() || null : null,
        customer_note: action === 'disagree_level' ? editText.trim() || null : null,
      });
      if (res.status === 'confirmed') {
        setDraft({
          intake: { problem: res.final_problem, price_tier: res.price_tier },
          voiceKey: voiceKeys[0] ?? null,
          imageKeys,
        });
        router.push({ pathname: '/customer/new-request', params: { mode: 'intake' } });
      } else {
        setResult({ problem: res.problem, tier: res.price_tier });
        setExplanation(res.explanation);
        setEditMode(null);
        setEditText('');
        scrollDown();
      }
    } catch {
      setExplanation(t('ai.failed'));
    }
  }

  const unsupported = result?.problem.category === 'unsupported';
  const sendable = !!text.trim() || images.some((i) => i.key);

  return (
    <Screen>
      <OfflineBanner />
      <Header title={t('ai.title')} onBack={() => router.back()} />
      <KeyboardAvoidingView
        behavior={Platform.OS === 'ios' ? 'padding' : undefined}
        className="flex-1"
      >
        <ScrollView
          ref={scroll}
          contentContainerClassName="gap-3 px-4 pb-4"
          keyboardShouldPersistTaps="handled"
          onContentSizeChange={scrollDown}
        >
          {bubbles.map((b) => (
            <ChatBubble
              key={b.id}
              b={b}
              onQuickReply={(q) => void sendTurn({ text: q, voiceUri: null, images: [] })}
              onPhoto={() => void pickImage('camera')}
              onRetry={() => lastTurn && void sendTurn(lastTurn, true)}
              disabled={busy || !!result}
            />
          ))}
          {busy ? (
            <View className="flex-row items-center gap-2 self-start rounded-card bg-soft px-4 py-3">
              <ActivityIndicator color={c.teal} />
              <T size="sm" muted>
                {t('ai.thinking')}
              </T>
            </View>
          ) : null}

          {result ? (
            <View className="gap-3">
              <IntakeSummary
                intake={{ problem: result.problem, price_tier: result.tier }}
                audience="customer"
              />
              {explanation ? (
                <View className="rounded-btn bg-soft p-3">
                  <T size="sm">{explanation}</T>
                </View>
              ) : null}

              {unsupported ? (
                <Button
                  title={t('ai.pickTradeInstead')}
                  variant="secondary"
                  icon="view-grid-outline"
                  onPress={() => router.replace('/customer/home')}
                />
              ) : editMode ? (
                <View className="gap-3">
                  <Field
                    label={editMode === 'edit' ? t('ai.editLabel') : t('ai.disagreeLabel')}
                    value={editText}
                    onChangeText={setEditText}
                    multiline
                    autoFocus
                    maxLength={500}
                  />
                  <View className="flex-row gap-3">
                    <Button
                      title={t('common.cancel')}
                      variant="secondary"
                      className="flex-1"
                      onPress={() => setEditMode(null)}
                    />
                    <Button
                      title={t('ai.update')}
                      className="flex-[2]"
                      loading={confirm.isPending}
                      disabled={!editText.trim()}
                      onPress={() => void onConfirm(editMode)}
                    />
                  </View>
                </View>
              ) : (
                <View className="gap-2">
                  <Button
                    title={t('ai.agree')}
                    icon="check-circle"
                    loading={confirm.isPending}
                    onPress={() => void onConfirm('agree')}
                  />
                  <View className="flex-row gap-2">
                    <Button
                      title={t('ai.edit')}
                      variant="secondary"
                      size="md"
                      icon="pencil"
                      className="flex-1"
                      onPress={() => setEditMode('edit')}
                    />
                    <Button
                      title={t('ai.disagree')}
                      variant="secondary"
                      size="md"
                      icon="scale-balance"
                      className="flex-1"
                      onPress={() => setEditMode('disagree_level')}
                    />
                  </View>
                </View>
              )}
            </View>
          ) : null}
        </ScrollView>

        {!result ? (
          <View
            className="gap-3 border-t border-line bg-bg px-4 pt-3"
            style={{ paddingBottom: insets.bottom + 10 }}
          >
            {cameraDenied ? (
              <PermissionDenied message={t('permission.camera')} icon="camera-off" />
            ) : null}
            {images.length ? (
              <ScrollView horizontal contentContainerClassName="gap-2">
                {images.map((m) => (
                  <View key={m.uri} className="h-16 w-16 overflow-hidden rounded-btn bg-soft">
                    <Image source={{ uri: m.uri }} className="h-full w-full" />
                    {!m.key ? (
                      <View className="absolute inset-0 items-center justify-center bg-ink/40">
                        {m.failed ? (
                          <Icon name="alert" color={c.bad} />
                        ) : (
                          <ActivityIndicator color="#FFFFFF" />
                        )}
                      </View>
                    ) : null}
                    <Pressable
                      accessibilityRole="button"
                      accessibilityLabel="Remove photo"
                      onPress={() => setImages((all) => all.filter((x) => x.uri !== m.uri))}
                      className="absolute right-0 top-0 h-6 w-6 items-center justify-center rounded-bl-btn bg-ink/70"
                    >
                      <Icon name="close" size={14} color="#FFFFFF" />
                    </Pressable>
                  </View>
                ))}
              </ScrollView>
            ) : null}

            {/* Voice first: stopping the recording sends it (with any photos / text) as one turn. */}
            <VoiceRecorder
              value={null}
              autoStart={!started}
              onChange={(uri) => {
                if (uri) void sendTurn({ text: text.trim() || null, voiceUri: uri, images });
              }}
            />
            <View className="flex-row items-center gap-2">
              <IconButton
                icon="camera-outline"
                label={t('ai.takePhoto')}
                onPress={() => void pickImage('camera')}
              />
              <IconButton
                icon="image-outline"
                label={t('ai.choosePhoto')}
                onPress={() => void pickImage('library')}
              />
              <TextInput
                value={text}
                onChangeText={setText}
                placeholder={t('ai.typePlaceholder')}
                placeholderTextColor={c.muted}
                accessibilityLabel={t('ai.typePlaceholder')}
                multiline
                maxLength={500}
                className="max-h-24 min-h-[44px] flex-1 rounded-btn border border-line bg-soft px-3 py-2 font-jakarta-md text-base text-ink"
              />
              <IconButton
                icon="send"
                label={t('ai.send')}
                color={sendable && !busy ? c.brand : c.muted}
                onPress={() =>
                  sendable && void sendTurn({ text: text.trim() || null, voiceUri: null, images })
                }
              />
            </View>
          </View>
        ) : null}
      </KeyboardAvoidingView>
    </Screen>
  );
}

function ChatBubble({
  b,
  onQuickReply,
  onPhoto,
  onRetry,
  disabled,
}: {
  b: Bubble;
  onQuickReply: (q: string) => void;
  onPhoto: () => void;
  onRetry: () => void;
  disabled: boolean;
}) {
  const { t } = useTranslation();
  const c = useColors();
  const mine = b.role === 'customer';
  return (
    <View className={cx('max-w-[88%] gap-2', mine ? 'items-end self-end' : 'self-start')}>
      <View
        className={cx(
          'gap-2 rounded-card px-4 py-3',
          mine ? 'rounded-br-md bg-brand' : 'rounded-bl-md bg-soft',
          b.error && 'border border-bad',
        )}
      >
        {!mine ? (
          <View className="flex-row items-center gap-1">
            <Icon name="creation" size={14} color={c.teal} />
            <T size="xs" weight="bold" className="text-teal">
              {t('ai.assistant')}
            </T>
          </View>
        ) : null}
        {b.images?.length ? (
          <View className="flex-row flex-wrap gap-1">
            {b.images.map((u) => (
              <Image key={u} source={{ uri: u }} className="h-24 w-24 rounded-btn" />
            ))}
          </View>
        ) : null}
        {b.voice ? (
          <View className="flex-row items-center gap-2">
            <Icon name="microphone" size={18} color="#FFFFFF" />
            <T size="sm" weight="semibold" className="text-white">
              {t('ai.voiceNote')}
            </T>
          </View>
        ) : null}
        {b.text ? <T className={mine ? 'text-white' : undefined}>{b.text}</T> : null}
        {b.transcript ? (
          <T size="sm" className={mine ? 'italic text-white/85' : 'italic'}>
            {t('ai.heard')} “{b.transcript}”
          </T>
        ) : null}
      </View>

      {b.quickReplies?.length && !disabled ? (
        <View className="flex-row flex-wrap gap-2">
          {b.quickReplies.map((q) => (
            <Chip key={q} label={q} onPress={() => onQuickReply(q)} />
          ))}
        </View>
      ) : null}
      {b.suggestImage && !disabled ? (
        <Chip label={t('ai.addPhoto')} icon="camera-outline" onPress={onPhoto} />
      ) : null}
      {b.error ? <Chip label={t('common.retry')} icon="refresh" onPress={onRetry} /> : null}
    </View>
  );
}
