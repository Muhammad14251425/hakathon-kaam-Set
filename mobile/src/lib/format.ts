import type { TFunction } from 'i18next';

export function rs(amount: number): string {
  return Math.round(amount).toLocaleString('en-PK');
}

export function etaText(t: TFunction, minutes: number): string {
  if (minutes >= 1440) return t('common.tomorrow');
  if (minutes >= 60) {
    const h = Math.round((minutes / 60) * 10) / 10;
    return t('common.hours', { count: h });
  }
  return t('common.minutes', { count: minutes });
}

export function timeAgo(t: TFunction, iso: string): string {
  const diff = Math.max(0, Date.now() - new Date(iso).getTime()) / 60000;
  if (diff < 1) return t('common.justNow');
  if (diff < 60) return t('common.minAgo', { count: Math.floor(diff) });
  if (diff < 1440) return t('common.hrAgo', { count: Math.floor(diff / 60) });
  return t('common.dayAgo', { count: Math.floor(diff / 1440) });
}

export function km(value: number): string {
  return (Math.round(value * 10) / 10).toFixed(1);
}

/** Positive % for display; workers with no ratings show null (rendered as "New"). */
export function pctPositive(up: number, down: number): number | null {
  const total = up + down;
  return total === 0 ? null : Math.round((up / total) * 100);
}

/** Accepts 03XXXXXXXXX, 3XXXXXXXXX, 923XXXXXXXXX or +923XXXXXXXXX (spaces/dashes ignored). */
export function normalizePkPhone(input: string): string | null {
  const digits = input.replace(/[\s-]/g, '');
  const m = /^(?:\+?92|0)?(3\d{9})$/.exec(digits);
  return m ? `+92${m[1]}` : null;
}

export function displayPhone(e164: string): string {
  const m = /^\+92(3\d{2})(\d{7})$/.exec(e164);
  return m ? `0${m[1]} ${m[2]}` : e164;
}

export function initials(name: string | null | undefined): string {
  if (!name) return '?';
  const parts = name.trim().split(/\s+/);
  return ((parts[0]?.[0] ?? '') + (parts[1]?.[0] ?? '')).toUpperCase() || '?';
}

export function firstName(name: string | null | undefined): string {
  return name?.trim().split(/\s+/)[0] ?? '';
}
