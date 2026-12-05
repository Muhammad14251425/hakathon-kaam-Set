import { zodResolver } from '@hookform/resolvers/zod';
import { Redirect, router } from 'expo-router';
import { Controller, useForm } from 'react-hook-form';
import { useTranslation } from 'react-i18next';
import { KeyboardAvoidingView, Platform, View } from 'react-native';
import { z } from 'zod';

import { ApiError } from '@/api/client';
import { useRequestOtp } from '@/api/hooks';
import { OfflineBanner } from '@/components/states';
import { Button, Field, Icon, Screen, T } from '@/components/ui';
import { normalizePkPhone } from '@/lib/format';
import { useAuth } from '@/store/auth';

export default function PhoneScreen() {
  const { t } = useTranslation();
  const token = useAuth((s) => s.accessToken);
  const requestOtp = useRequestOtp();

  const schema = z.object({
    phone: z.string().refine((v) => normalizePkPhone(v) !== null, t('auth.phoneInvalid')),
  });
  const { control, handleSubmit, formState, setError } = useForm<z.infer<typeof schema>>({
    resolver: zodResolver(schema),
    defaultValues: { phone: '' },
  });

  if (token) return <Redirect href="/" />;

  const onSubmit = handleSubmit(async ({ phone }) => {
    const e164 = normalizePkPhone(phone);
    if (!e164) return;
    try {
      await requestOtp.mutateAsync(e164);
      router.push({ pathname: '/otp', params: { phone: e164 } });
    } catch (e) {
      const msg =
        e instanceof ApiError && e.code === 'OTP_SEND_FAILED'
          ? t('auth.sendFailed')
          : e instanceof ApiError && e.code === 'RATE_LIMITED'
            ? t('auth.rateLimited')
            : e instanceof ApiError && e.code === 'INVALID_PHONE'
              ? t('auth.phoneInvalid')
              : t('common.error');
      setError('phone', { message: msg });
    }
  });

  return (
    <Screen edges={['top', 'bottom']}>
      <OfflineBanner />
      <KeyboardAvoidingView
        behavior={Platform.OS === 'ios' ? 'padding' : undefined}
        className="flex-1 justify-between px-6 pb-6 pt-12"
      >
        <View className="gap-4">
          <View className="h-20 w-20 items-center justify-center rounded-3xl bg-brand">
            <Icon name="hammer-wrench" size={44} color="#FFFFFF" />
          </View>
          <T weight="extrabold" size="4xl" accessibilityRole="header">
            {t('auth.welcome')}
          </T>
          <T size="lg" muted>
            {t('auth.tagline')}
          </T>
          <Controller
            control={control}
            name="phone"
            render={({ field: { onChange, onBlur, value } }) => (
              <Field
                className="mt-6"
                label={t('auth.phoneLabel')}
                placeholder={t('auth.phonePlaceholder')}
                keyboardType="phone-pad"
                textContentType="telephoneNumber"
                autoComplete="tel"
                autoFocus
                maxLength={16}
                value={value}
                onChangeText={onChange}
                onBlur={onBlur}
                onSubmitEditing={() => void onSubmit()}
                error={formState.errors.phone?.message}
              />
            )}
          />
        </View>
        <Button
          title={t('auth.sendCode')}
          icon="message-processing-outline"
          onPress={() => void onSubmit()}
          loading={requestOtp.isPending}
        />
      </KeyboardAvoidingView>
    </Screen>
  );
}
