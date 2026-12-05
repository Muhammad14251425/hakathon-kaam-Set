import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';
import { getLocales } from 'expo-localization';

import en from './en.json';

// To add Urdu: create ur.json with the same keys, add it below, and call
// I18nManager.forceRTL(true) when switching to it (needs an app reload).
export const resources = { en: { translation: en } } as const;

export const supportedLanguages = Object.keys(resources) as (keyof typeof resources)[];

const deviceLang = getLocales()[0]?.languageCode ?? 'en';

// eslint-disable-next-line import/no-named-as-default-member
void i18n.use(initReactI18next).init({
  resources,
  lng: supportedLanguages.includes(deviceLang as 'en') ? deviceLang : 'en',
  fallbackLng: 'en',
  interpolation: { escapeValue: false },
  returnNull: false,
});

export default i18n;
