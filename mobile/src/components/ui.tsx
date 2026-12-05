import { MaterialCommunityIcons } from '@expo/vector-icons';
import * as haptics from '@/lib/haptics';
import type { ComponentProps, ReactNode } from 'react';
import {
  ActivityIndicator,
  KeyboardAvoidingView,
  Pressable,
  Text,
  TextInput,
  View,
  type PressableProps,
  type TextInputProps,
  type TextProps,
} from 'react-native';
import { SafeAreaView, type Edge } from 'react-native-safe-area-context';

import { initials } from '@/lib/format';
import { useColors } from '@/theme/tokens';

export type IconName = ComponentProps<typeof MaterialCommunityIcons>['name'];

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(' ');
}

// ---------- Text ----------

const weights = {
  regular: 'font-jakarta',
  medium: 'font-jakarta-md',
  semibold: 'font-jakarta-sb',
  bold: 'font-jakarta-b',
  extrabold: 'font-jakarta-xb',
} as const;

const sizes = {
  xs: 'text-xs',
  sm: 'text-sm',
  base: 'text-base',
  lg: 'text-lg',
  xl: 'text-xl',
  '2xl': 'text-2xl',
  '3xl': 'text-3xl',
  '4xl': 'text-4xl',
} as const;

type TProps = TextProps & {
  weight?: keyof typeof weights;
  size?: keyof typeof sizes;
  muted?: boolean;
  className?: string;
};

export function T({ weight = 'regular', size = 'base', muted, className, ...rest }: TProps) {
  return (
    <Text
      className={cx(weights[weight], sizes[size], muted ? 'text-muted' : 'text-ink', className)}
      maxFontSizeMultiplier={1.6}
      {...rest}
    />
  );
}

// ---------- Icon ----------

export function Icon({
  name,
  size = 22,
  color,
}: {
  name: IconName;
  size?: number;
  color?: string;
}) {
  const c = useColors();
  return <MaterialCommunityIcons name={name} size={size} color={color ?? c.ink} />;
}

// ---------- Screen ----------

export function Screen({
  children,
  edges = ['top'],
  className,
}: {
  children: ReactNode;
  edges?: Edge[];
  className?: string;
}) {
  // Android apps are edge-to-edge (SDK 58), so the window no longer resizes for the keyboard.
  // Every screen pads itself above the keyboard here; screens must not add their own.
  return (
    <SafeAreaView edges={edges} className={cx('flex-1 bg-bg', className)}>
      <KeyboardAvoidingView behavior="padding" style={{ flex: 1 }}>
        {children}
      </KeyboardAvoidingView>
    </SafeAreaView>
  );
}

// ---------- Button ----------

type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger' | 'teal';

const buttonBg: Record<ButtonVariant, string> = {
  primary: 'bg-brand active:bg-brand-dark',
  secondary: 'bg-soft border border-line active:opacity-80',
  ghost: 'bg-transparent active:bg-soft',
  danger: 'bg-transparent border border-bad active:opacity-80',
  teal: 'bg-teal active:opacity-90',
};

const buttonText: Record<ButtonVariant, string> = {
  primary: 'text-white',
  secondary: 'text-ink',
  ghost: 'text-brand',
  danger: 'text-bad',
  teal: 'text-white',
};

export function Button({
  title,
  onPress,
  variant = 'primary',
  icon,
  loading,
  disabled,
  size = 'lg',
  className,
  accessibilityLabel,
}: {
  title: string;
  onPress?: () => void;
  variant?: ButtonVariant;
  icon?: IconName;
  loading?: boolean;
  disabled?: boolean;
  size?: 'md' | 'lg';
  className?: string;
  accessibilityLabel?: string;
}) {
  const isDisabled = disabled || loading;
  const fg = variant === 'primary' || variant === 'teal' ? '#FFFFFF' : undefined;
  const c = useColors();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={accessibilityLabel ?? title}
      accessibilityState={{ disabled: !!isDisabled, busy: !!loading }}
      disabled={isDisabled}
      onPress={() => {
        haptics.tap();
        onPress?.();
      }}
      className={cx(
        'flex-row items-center justify-center gap-2 rounded-btn px-5',
        size === 'lg' ? 'min-h-[56px]' : 'min-h-[44px]',
        buttonBg[variant],
        isDisabled && 'opacity-50',
        className,
      )}
    >
      {loading ? (
        <ActivityIndicator color={fg ?? c.brand} />
      ) : icon ? (
        <Icon
          name={icon}
          size={size === 'lg' ? 22 : 18}
          color={fg ?? (variant === 'danger' ? c.bad : variant === 'ghost' ? c.brand : c.ink)}
        />
      ) : null}
      <T weight="bold" size={size === 'lg' ? 'lg' : 'base'} className={buttonText[variant]}>
        {title}
      </T>
    </Pressable>
  );
}

export function IconButton({
  icon,
  onPress,
  label,
  className,
  color,
}: {
  icon: IconName;
  onPress?: () => void;
  label: string;
  className?: string;
  color?: string;
}) {
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={label}
      onPress={onPress}
      hitSlop={6}
      className={cx(
        'h-11 w-11 items-center justify-center rounded-full bg-soft active:opacity-70',
        className,
      )}
    >
      <Icon name={icon} color={color} />
    </Pressable>
  );
}

// ---------- Chip ----------

export function Chip({
  label,
  selected,
  onPress,
  icon,
  sub,
  className,
}: {
  label: string;
  selected?: boolean;
  onPress?: () => void;
  icon?: IconName;
  sub?: string;
  className?: string;
}) {
  const c = useColors();
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityState={{ selected: !!selected }}
      accessibilityLabel={sub ? `${label}, ${sub}` : label}
      onPress={onPress}
      className={cx(
        'min-h-[44px] flex-row items-center justify-center gap-1.5 rounded-full border px-4',
        selected ? 'border-brand bg-brand' : 'border-line bg-bg active:bg-soft',
        className,
      )}
    >
      {icon ? <Icon name={icon} size={18} color={selected ? '#FFFFFF' : c.ink} /> : null}
      <View className="items-center">
        <T weight="semibold" size="sm" className={selected ? 'text-white' : 'text-ink'}>
          {label}
        </T>
        {sub ? (
          <T size="xs" className={selected ? 'text-white/80' : 'text-muted'}>
            {sub}
          </T>
        ) : null}
      </View>
    </Pressable>
  );
}

// ---------- Card ----------

export function Card({
  children,
  className,
  onPress,
  accessibilityLabel,
}: {
  children: ReactNode;
  className?: string;
  onPress?: PressableProps['onPress'];
  accessibilityLabel?: string;
}) {
  const cls = cx('rounded-card border border-line bg-bg p-4', className);
  if (onPress) {
    return (
      <Pressable
        accessibilityRole="button"
        accessibilityLabel={accessibilityLabel}
        onPress={onPress}
        className={cx(cls, 'active:opacity-80')}
      >
        {children}
      </Pressable>
    );
  }
  return <View className={cls}>{children}</View>;
}

// ---------- Avatar ----------

export function Avatar({ name, size = 48 }: { name: string | null | undefined; size?: number }) {
  return (
    <View
      accessible={false}
      className="items-center justify-center rounded-full bg-teal"
      style={{ width: size, height: size }}
    >
      <T weight="bold" className="text-white" style={{ fontSize: size * 0.38 }}>
        {initials(name)}
      </T>
    </View>
  );
}

// ---------- Inputs ----------

export function Field({
  label,
  error,
  hint,
  className,
  ...input
}: TextInputProps & { label?: string; error?: string; hint?: string; className?: string }) {
  const c = useColors();
  return (
    <View className={cx('gap-1.5', className)}>
      {label ? (
        <T weight="semibold" size="sm">
          {label}
        </T>
      ) : null}
      <TextInput
        accessibilityLabel={label}
        placeholderTextColor={c.muted}
        className={cx(
          'min-h-[52px] rounded-btn border bg-soft px-4 font-jakarta-md text-base text-ink',
          error ? 'border-bad' : 'border-line',
          input.multiline && 'min-h-[96px] py-3',
        )}
        textAlignVertical={input.multiline ? 'top' : 'center'}
        {...input}
      />
      {error ? (
        <T size="sm" className="text-bad">
          {error}
        </T>
      ) : hint ? (
        <T size="sm" muted>
          {hint}
        </T>
      ) : null}
    </View>
  );
}

// ---------- Layout bits ----------

export function SectionTitle({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <T weight="bold" size="lg" className={cx('mb-3', className)} accessibilityRole="header">
      {children}
    </T>
  );
}

export function Skeleton({ className }: { className?: string }) {
  return <View className={cx('rounded-btn bg-soft', className)} />;
}

export function Divider() {
  return <View className="h-px bg-line" />;
}

export function Header({
  title,
  onBack,
  right,
}: {
  title: string;
  onBack?: () => void;
  right?: ReactNode;
}) {
  return (
    <View className="min-h-[56px] flex-row items-center gap-3 px-4">
      {onBack ? <IconButton icon="arrow-left" label="Back" onPress={onBack} /> : null}
      <T weight="bold" size="xl" className="flex-1" accessibilityRole="header" numberOfLines={1}>
        {title}
      </T>
      {right}
    </View>
  );
}
