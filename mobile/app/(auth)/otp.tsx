import { router, useLocalSearchParams } from 'expo-router';
import { useEffect, useRef, useState, type ComponentRef } from 'react';
import { useTranslation } from 'react-i18next';
import { Pressable, TextInput, View } from 'react-native';

import { ApiError } from '@/api/client';
import { useRequestOtp, useVerifyOtp } from '@/api/hooks';
import { Button, cx, Header, Screen, T } from '@/components/ui';
import { displayPhone } from '@/lib/format';

const LEN = 6;
const RESEND_SECONDS = 30;

export default function OtpScreen() {
  const { t } = useTranslation();
  const { phone = '' } = useLocalSearchParams<{ phone: string }>();
  const verify = useVerifyOtp();
  const resend = useRequestOtp();
  const [code, setCode] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [seconds, setSeconds] = useState(RESEND_SECONDS);
  const input = useRef<ComponentRef<typeof TextInput>>(null);

  useEffect(() => {
    if (seconds <= 0) return;
    const id = setTimeout(() => setSeconds((s) => s - 1), 1000);
    return () => clearTimeout(id);
  }, [seconds]);

  async function submit(value: string) {
    setError(null);
    try {
      const res = await verify.mutateAsync({ phone, code: value });
      router.replace(res.user.name ? '/' : '/choose-role');
    } catch (e) {
      setCode('');
      setError(
        e instanceof ApiError && e.code === 'OTP_SEND_FAILED'
          ? t('auth.sendFailed')
          : e instanceof ApiError && e.code === 'RATE_LIMITED'
            ? t('auth.rateLimited')
            : e instanceof ApiError && e.status < 500 && e.code !== 'NETWORK'
              ? t('auth.otpWrong')
              : t('common.error'),
      );
      input.current?.focus();
    }
  }

  function onChange(v: string) {
    const digits = v.replace(/\D/g, '').slice(0, LEN);
    setCode(digits);
    if (digits.length === LEN && !verify.isPending) void submit(digits);
  }

  async function onResend() {
    setError(null);
    try {
      await resend.mutateAsync(phone);
      setSeconds(RESEND_SECONDS);
    } catch (e) {
      setError(
        e instanceof ApiError && e.code === 'RATE_LIMITED'
          ? t('auth.rateLimited')
          : t('common.error'),
      );
    }
  }

  return (
    <Screen edges={['top', 'bottom']}>
      <Header title="" onBack={() => router.back()} />
      <View className="flex-1 gap-4 px-6 pt-4">
        <T weight="extrabold" size="3xl" accessibilityRole="header">
          {t('auth.otpTitle')}
        </T>
        <T muted size="lg">
          {t('auth.otpSubtitle', { phone: displayPhone(phone) })}
        </T>

        <Pressable
          onPress={() => input.current?.focus()}
          accessible={false}
          className="mt-4 flex-row justify-between"
        >
          {Array.from({ length: LEN }, (_, i) => {
            const focused = i === code.length || (i === LEN - 1 && code.length === LEN);
            return (
              <View
                key={i}
                className={cx(
                  'h-14 w-12 items-center justify-center rounded-btn border-2 bg-soft',
                  error ? 'border-bad' : focused ? 'border-brand' : 'border-line',
                )}
              >
                <T weight="bold" size="2xl">
                  {code[i] ?? ''}
                </T>
              </View>
            );
          })}
        </Pressable>
        {/* One real input drives the six boxes, so paste and SMS autofill work. */}
        <TextInput
          ref={input}
          value={code}
          onChangeText={onChange}
          keyboardType="number-pad"
          textContentType="oneTimeCode"
          autoComplete="sms-otp"
          autoFocus
          maxLength={LEN}
          accessibilityLabel={t('auth.otpTitle')}
          className="absolute h-px w-px opacity-0"
        />

        {error ? (
          <T className="text-bad" accessibilityRole="alert">
            {error}
          </T>
        ) : null}

        <View className="mt-2 flex-row items-center justify-between">
          {seconds > 0 ? (
            <T muted>{t('auth.resendIn', { seconds })}</T>
          ) : (
            <Button
              title={t('auth.resend')}
              variant="ghost"
              size="md"
              onPress={() => void onResend()}
              loading={resend.isPending}
            />
          )}
          <Button
            title={t('auth.changeNumber')}
            variant="ghost"
            size="md"
            onPress={() => router.back()}
          />
        </View>
      </View>
      <View className="px-6 pb-6">
        <Button
          title={t('common.continue')}
          onPress={() => void submit(code)}
          disabled={code.length !== LEN}
          loading={verify.isPending}
        />
      </View>
    </Screen>
  );
}
