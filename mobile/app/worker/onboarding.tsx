import { zodResolver } from '@hookform/resolvers/zod';
import { router } from 'expo-router';
import { useEffect } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { useTranslation } from 'react-i18next';
import { KeyboardAvoidingView, Platform, ScrollView, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import { z } from 'zod';

import { useMe, useSaveWorkerProfile } from '@/api/hooks';
import { TRADE_SLUGS, type RadiusKm, type TradeSlug } from '@/api/types';
import { Map } from '@/components/Map';
import { PermissionDenied } from '@/components/states';
import { tradeIcons } from '@/components/trade';
import { Button, Chip, Field, Header, Screen, SectionTitle, T } from '@/components/ui';
import { areaNameFor, KARACHI, useCurrentLocation } from '@/lib/location';
import { useAuth } from '@/store/auth';

const schema = z.object({
  trade_slug: z.enum(TRADE_SLUGS as [TradeSlug, ...TradeSlug[]]),
  name: z.string().trim().min(2).max(60),
  cnic: z
    .string()
    .trim()
    .regex(/^(\d{5}-?\d{7}-?\d)?$/, '42101-1234567-1')
    .optional(),
  experience_years: z
    .string()
    .regex(/^\d{0,2}$/)
    .optional(),
  base_area_name: z.string().trim().min(2).max(120),
  work_radius_km: z.union([z.literal(1), z.literal(3), z.literal(5)]),
  lat: z.number(),
  lng: z.number(),
});
type Form = z.infer<typeof schema>;

export default function Onboarding() {
  const { t } = useTranslation();
  const insets = useSafeAreaInsets();
  const user = useAuth((s) => s.user);
  const setActiveRole = useAuth((s) => s.setActiveRole);
  const me = useMe();
  const save = useSaveWorkerProfile();
  const loc = useCurrentLocation();
  const existing = me.data?.worker_profile;

  const { control, handleSubmit, setValue, reset, formState } = useForm<Form>({
    resolver: zodResolver(schema),
    defaultValues: {
      name: user?.name ?? '',
      cnic: '',
      experience_years: '',
      base_area_name: '',
      work_radius_km: 3,
      lat: KARACHI.lat,
      lng: KARACHI.lng,
    },
  });

  // Editing an existing profile: load its values.
  useEffect(() => {
    if (!existing) return;
    reset({
      trade_slug: existing.trade_slug,
      name: user?.name ?? '',
      cnic: existing.cnic ?? '',
      experience_years: existing.experience_years?.toString() ?? '',
      base_area_name: existing.base_area_name,
      work_radius_km: existing.work_radius_km,
      lat: existing.base_lat,
      lng: existing.base_lng,
    });
  }, [existing, reset, user?.name]);

  // First-time setup: start from GPS.
  useEffect(() => {
    if (existing || !loc.coords) return;
    setValue('lat', loc.coords.lat);
    setValue('lng', loc.coords.lng);
    if (loc.area) setValue('base_area_name', loc.area);
  }, [existing, loc.coords, loc.area, setValue]);

  const [lat, lng, radius] = useWatch({ control, name: ['lat', 'lng', 'work_radius_km'] });

  const moveTo = async (c: { lat: number; lng: number }) => {
    setValue('lat', c.lat);
    setValue('lng', c.lng);
    const a = await areaNameFor(c);
    if (a) setValue('base_area_name', a);
  };

  const onSubmit = handleSubmit(async (f) => {
    await save.mutateAsync({
      trade_slug: f.trade_slug,
      name: f.name,
      cnic: f.cnic || null,
      experience_years: f.experience_years ? Number(f.experience_years) : null,
      base_lat: f.lat,
      base_lng: f.lng,
      base_area_name: f.base_area_name,
      work_radius_km: f.work_radius_km,
    });
    await me.refetch();
    setActiveRole('worker');
    router.replace('/worker/requests');
  });

  return (
    <Screen>
      <Header
        title={t('onboarding.title')}
        onBack={router.canGoBack() ? () => router.back() : undefined}
      />
      <KeyboardAvoidingView
        behavior={Platform.OS === 'ios' ? 'padding' : undefined}
        className="flex-1"
      >
        <ScrollView contentContainerClassName="gap-6 px-5 pb-8" keyboardShouldPersistTaps="handled">
          <View>
            <SectionTitle>{t('onboarding.trade')}</SectionTitle>
            <Controller
              control={control}
              name="trade_slug"
              render={({ field }) => (
                <View className="flex-row flex-wrap gap-2">
                  {TRADE_SLUGS.map((s) => (
                    <Chip
                      key={s}
                      icon={tradeIcons[s]}
                      label={t(`trades.${s}`)}
                      selected={field.value === s}
                      onPress={() => field.onChange(s)}
                    />
                  ))}
                </View>
              )}
            />
            {formState.errors.trade_slug ? (
              <T className="mt-2 text-bad">{t('onboarding.trade')}</T>
            ) : null}
          </View>

          <Controller
            control={control}
            name="name"
            render={({ field }) => (
              <Field
                label={t('onboarding.name')}
                value={field.value}
                onChangeText={field.onChange}
                autoCapitalize="words"
                error={formState.errors.name ? t('auth.nameLabel') : undefined}
              />
            )}
          />
          <View className="flex-row gap-3">
            <Controller
              control={control}
              name="cnic"
              render={({ field }) => (
                <Field
                  className="flex-[2]"
                  label={t('onboarding.cnic')}
                  placeholder={t('onboarding.cnicPlaceholder')}
                  keyboardType="number-pad"
                  value={field.value}
                  onChangeText={field.onChange}
                  maxLength={15}
                  error={formState.errors.cnic?.message}
                />
              )}
            />
            <Controller
              control={control}
              name="experience_years"
              render={({ field }) => (
                <Field
                  className="flex-1"
                  label={t('onboarding.experience')}
                  keyboardType="number-pad"
                  value={field.value}
                  onChangeText={field.onChange}
                  maxLength={2}
                />
              )}
            />
          </View>

          <View className="gap-3">
            <SectionTitle className="mb-0">{t('onboarding.baseLocation')}</SectionTitle>
            {loc.perm === 'denied' ? (
              <PermissionDenied message={t('permission.location')} icon="map-marker-off" />
            ) : null}
            <Map
              className="h-56"
              center={{ lat, lng }}
              radiusKm={radius}
              markers={[{ id: 'base', kind: 'worker', lat, lng }]}
              onPress={(c) => void moveTo(c)}
              accessibilityLabel={t('onboarding.pickOnMap')}
            />
            <T size="sm" muted>
              {t('onboarding.pickOnMap')}
            </T>
            <Button
              title={t('onboarding.useGps')}
              variant="secondary"
              size="md"
              icon="crosshairs-gps"
              loading={loc.loading}
              onPress={() => void loc.locate().then((c) => c && moveTo(c))}
            />
            <Controller
              control={control}
              name="base_area_name"
              render={({ field }) => (
                <Field
                  label={t('onboarding.areaName')}
                  placeholder={t('newRequest.areaPlaceholder')}
                  value={field.value}
                  onChangeText={field.onChange}
                  error={formState.errors.base_area_name ? t('onboarding.areaName') : undefined}
                />
              )}
            />
          </View>

          <View>
            <SectionTitle>{t('onboarding.radius')}</SectionTitle>
            <Controller
              control={control}
              name="work_radius_km"
              render={({ field }) => (
                <View className="flex-row gap-2">
                  {([1, 3, 5] as RadiusKm[]).map((r) => (
                    <Chip
                      key={r}
                      className="flex-1"
                      label={t('common.km', { km: r })}
                      selected={field.value === r}
                      onPress={() => field.onChange(r)}
                    />
                  ))}
                </View>
              )}
            />
          </View>
          {save.isError ? <T className="text-bad">{save.error.message}</T> : null}
        </ScrollView>
        <View
          className="border-t border-line px-5 pt-3"
          style={{ paddingBottom: insets.bottom + 12 }}
        >
          <Button
            title={existing ? t('common.save') : t('onboarding.finish')}
            icon="check"
            onPress={() => void onSubmit()}
            loading={save.isPending}
          />
        </View>
      </KeyboardAvoidingView>
    </Screen>
  );
}
