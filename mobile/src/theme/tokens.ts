import { useColorScheme } from 'react-native';

export const brand = {
  brand: '#F25C05',
  brandDark: '#C24702',
  teal: '#0B5D63',
  good: '#178A4C',
  bad: '#C83A3A',
} as const;

const light = { bg: '#FFFFFF', soft: '#F5F2EE', ink: '#141414', muted: '#6B6660', line: '#E7E2DC' };
const dark = { bg: '#141414', soft: '#1F1F1F', ink: '#F3F1EE', muted: '#A29D97', line: '#2E2E2E' };

export type Palette = typeof light & typeof brand;

export const radius = { card: 18, button: 14, chip: 999 } as const;

/** Minimum tap target, in points. */
export const TAP = 44;

/** Raw colour values for places that can't take a className (icons, maps, status bar). */
export function useColors(): Palette & { scheme: 'light' | 'dark' } {
  const scheme = useColorScheme() === 'dark' ? 'dark' : 'light';
  return { ...(scheme === 'dark' ? dark : light), ...brand, scheme };
}
