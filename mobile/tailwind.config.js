/** @type {import('tailwindcss').Config} */
module.exports = {
  content: ['./app/**/*.{ts,tsx}', './src/**/*.{ts,tsx}'],
  presets: [require('nativewind/preset')],
  darkMode: 'media',
  theme: {
    extend: {
      colors: {
        brand: { DEFAULT: '#F25C05', dark: '#C24702' },
        teal: { DEFAULT: '#0B5D63' },
        good: '#178A4C',
        bad: '#C83A3A',
        bg: 'rgb(var(--bg) / <alpha-value>)',
        soft: 'rgb(var(--soft) / <alpha-value>)',
        ink: 'rgb(var(--ink) / <alpha-value>)',
        muted: 'rgb(var(--muted) / <alpha-value>)',
        line: 'rgb(var(--line) / <alpha-value>)',
      },
      fontFamily: {
        jakarta: ['PlusJakartaSans_400Regular'],
        'jakarta-md': ['PlusJakartaSans_500Medium'],
        'jakarta-sb': ['PlusJakartaSans_600SemiBold'],
        'jakarta-b': ['PlusJakartaSans_700Bold'],
        'jakarta-xb': ['PlusJakartaSans_800ExtraBold'],
      },
      borderRadius: {
        card: '18px',
        btn: '14px',
      },
    },
  },
  plugins: [],
};
