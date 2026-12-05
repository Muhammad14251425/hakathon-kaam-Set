import {
  RecordingPresets,
  requestRecordingPermissionsAsync,
  setAudioModeAsync,
  useAudioPlayer,
  useAudioPlayerStatus,
  useAudioRecorder,
  useAudioRecorderState,
} from 'expo-audio';
import * as Haptics from 'expo-haptics';
import { useEffect, useEffectEvent, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Pressable, View } from 'react-native';

import { useColors } from '@/theme/tokens';
import { PermissionDenied } from './states';
import { cx, Icon, T } from './ui';

const BARS = 36;
const MAX_MS = 120_000;

function fmt(ms: number): string {
  const s = Math.floor(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

/** Map metering dB (-160..0) to 0..1. */
function level(db: number | undefined): number {
  if (db === undefined) return 0.15;
  return Math.max(0.08, Math.min(1, (db + 55) / 55));
}

export function Waveform({
  levels,
  color,
  progress,
}: {
  levels: number[];
  color: string;
  progress?: number;
}) {
  const c = useColors();
  return (
    <View className="h-12 flex-1 flex-row items-center gap-[3px]" accessible={false}>
      {levels.map((l, i) => (
        <View
          key={i}
          className="flex-1 rounded-full"
          style={{
            height: `${Math.round(l * 100)}%`,
            backgroundColor:
              progress === undefined || i / levels.length <= progress ? color : c.line,
          }}
        />
      ))}
    </View>
  );
}

/** Deterministic pseudo-waveform for a recorded clip we don't have samples for. */
function staticLevels(seed: string): number[] {
  let h = 0;
  for (const ch of seed) h = (h * 31 + ch.charCodeAt(0)) | 0;
  return Array.from({ length: BARS }, (_, i) => {
    h = (h * 1103515245 + 12345) | 0;
    const r = ((h >>> 16) & 0xff) / 255;
    return 0.2 + 0.8 * Math.abs(Math.sin(i / 3)) * (0.5 + r / 2);
  });
}

/**
 * Big voice-first recorder. Tap to start, tap to stop; redo clears it.
 * Calls onChange(uri) when a clip is ready and onChange(null) on redo.
 */
export function VoiceRecorder({
  value,
  onChange,
  autoStart,
}: {
  value: string | null;
  onChange: (uri: string | null) => void;
  autoStart?: boolean;
}) {
  const { t } = useTranslation();
  const c = useColors();
  const recorder = useAudioRecorder({ ...RecordingPresets.HIGH_QUALITY, isMeteringEnabled: true });
  const state = useAudioRecorderState(recorder, 100);
  const [levels, setLevels] = useState<number[]>(() => Array(BARS).fill(0.08));
  const [denied, setDenied] = useState(false);
  const started = useRef(false);

  const onTick = useEffectEvent(() => {
    const s = recorder.getStatus();
    setLevels((prev) => [...prev.slice(1), level(s.metering)]);
    if (s.durationMillis >= MAX_MS) void stop();
  });

  // Sample the mic level for the live waveform, and stop at the max length.
  useEffect(() => {
    if (!state.isRecording) return;
    const id = setInterval(onTick, 100);
    return () => clearInterval(id);
  }, [state.isRecording]);

  async function start() {
    const perm = await requestRecordingPermissionsAsync();
    if (!perm.granted) {
      setDenied(true);
      return;
    }
    setDenied(false);
    await setAudioModeAsync({ playsInSilentMode: true, allowsRecording: true });
    await recorder.prepareToRecordAsync();
    recorder.record();
    void Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Medium);
  }

  async function stop() {
    await recorder.stop();
    await setAudioModeAsync({ allowsRecording: false });
    void Haptics.notificationAsync(Haptics.NotificationFeedbackType.Success);
    onChange(recorder.uri);
  }

  useEffect(() => {
    if (autoStart && !started.current && !value) {
      started.current = true;
      void start();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoStart]);

  if (denied) return <PermissionDenied message={t('permission.mic')} icon="microphone-off" />;

  if (value && !state.isRecording) {
    return (
      <View className="gap-2">
        <VoicePlayer uri={value} />
        <Pressable
          accessibilityRole="button"
          onPress={() => {
            onChange(null);
            setLevels(Array(BARS).fill(0.08));
            void start();
          }}
          className="min-h-[44px] flex-row items-center gap-2 self-start px-1"
        >
          <Icon name="restart" size={20} color={c.brand} />
          <T weight="bold" className="text-brand">
            {t('newRequest.redo')}
          </T>
        </Pressable>
      </View>
    );
  }

  const recording = state.isRecording;
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={recording ? t('newRequest.recording') : t('newRequest.recordHint')}
      onPress={() => void (recording ? stop() : start())}
      className={cx(
        'flex-row items-center gap-4 rounded-card p-4',
        recording ? 'bg-brand' : 'bg-brand/10',
      )}
    >
      <View
        className={cx(
          'h-16 w-16 items-center justify-center rounded-full',
          recording ? 'bg-white' : 'bg-brand',
        )}
      >
        <Icon
          name={recording ? 'stop' : 'microphone'}
          size={34}
          color={recording ? c.brand : '#FFFFFF'}
        />
      </View>
      <View className="flex-1 gap-1">
        {recording ? (
          <>
            <Waveform levels={levels} color="#FFFFFF" />
            <T weight="bold" size="sm" className="text-white">
              {fmt(state.durationMillis)} · {t('newRequest.recording')}
            </T>
          </>
        ) : (
          <T weight="bold" size="lg" className="text-brand">
            {t('newRequest.recordHint')}
          </T>
        )}
      </View>
    </Pressable>
  );
}

export function VoicePlayer({ uri, compact }: { uri: string; compact?: boolean }) {
  const c = useColors();
  const player = useAudioPlayer(uri);
  const status = useAudioPlayerStatus(player);
  const levels = useMemo(() => staticLevels(uri), [uri]);
  const progress = status.duration > 0 ? status.currentTime / status.duration : 0;

  useEffect(() => {
    if (status.didJustFinish) {
      void player.seekTo(0);
    }
  }, [status.didJustFinish, player]);

  const toggle = () => {
    if (status.playing) player.pause();
    else {
      void setAudioModeAsync({ playsInSilentMode: true });
      player.play();
    }
  };

  return (
    <View
      className={cx('flex-row items-center gap-3 rounded-card bg-teal/10', compact ? 'p-2' : 'p-3')}
    >
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={status.playing ? 'Pause voice note' : 'Play voice note'}
        onPress={toggle}
        className="h-11 w-11 items-center justify-center rounded-full bg-teal"
      >
        <Icon name={status.playing ? 'pause' : 'play'} size={24} color="#FFFFFF" />
      </Pressable>
      <Waveform levels={levels} color={c.teal} progress={progress} />
      <T weight="semibold" size="sm" className="min-w-[40px] text-teal">
        {fmt((status.playing ? status.currentTime : status.duration) * 1000)}
      </T>
    </View>
  );
}
