import Constants from 'expo-constants';

import { useAuth } from '@/store/auth';
import type { TokenPair } from './types';

function defaultBaseUrl(): string {
  // In dev, reach the backend on the same machine that serves the JS bundle.
  const host = Constants.expoConfig?.hostUri?.split(':')[0];
  return host ? `http://${host}:8080/api/v1` : 'http://localhost:8080/api/v1';
}

export const API_URL: string = process.env.EXPO_PUBLIC_API_URL ?? defaultBaseUrl();

export function wsUrl(token: string): string {
  return `${API_URL.replace(/^http/, 'ws')}/ws?token=${encodeURIComponent(token)}`;
}

export class ApiError extends Error {
  constructor(
    public status: number,
    public code: string,
    message: string,
    public details?: Record<string, unknown>,
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

type ErrorBody = { error?: { code?: string; message?: string; [k: string]: unknown } };

type Options = {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
  body?: unknown;
  query?: Record<string, string | number | undefined | null>;
  auth?: boolean;
};

let refreshing: Promise<boolean> | null = null;

async function refreshTokens(): Promise<boolean> {
  const { refreshToken, setTokens, signOut } = useAuth.getState();
  if (!refreshToken) return false;
  try {
    const res = await fetch(`${API_URL}/auth/refresh`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ refresh_token: refreshToken }),
    });
    if (!res.ok) {
      if (res.status === 401 || res.status === 403) signOut();
      return false;
    }
    const pair = (await res.json()) as TokenPair;
    setTokens(pair.access_token, pair.refresh_token);
    return true;
  } catch {
    return false;
  }
}

/** Refresh once even if many requests 401 at the same time. */
export function refreshOnce(): Promise<boolean> {
  refreshing ??= refreshTokens().finally(() => {
    refreshing = null;
  });
  return refreshing;
}

function buildUrl(path: string, query?: Options['query']): string {
  const url = `${API_URL}${path}`;
  if (!query) return url;
  const params = Object.entries(query)
    .filter(([, v]) => v !== undefined && v !== null && v !== '')
    .map(([k, v]) => `${encodeURIComponent(k)}=${encodeURIComponent(String(v))}`);
  return params.length ? `${url}?${params.join('&')}` : url;
}

export async function api<T>(path: string, opts: Options = {}, retried = false): Promise<T> {
  const { method = 'GET', body, query, auth = true } = opts;
  const headers: Record<string, string> = { Accept: 'application/json' };
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  if (auth) {
    const token = useAuth.getState().accessToken;
    if (token) headers.Authorization = `Bearer ${token}`;
  }

  let res: Response;
  try {
    res = await fetch(buildUrl(path, query), {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw new ApiError(0, 'NETWORK', 'Network request failed');
  }

  if (res.status === 401 && auth && !retried) {
    if (await refreshOnce()) return api<T>(path, opts, true);
    useAuth.getState().signOut();
  }

  if (res.status === 204) return undefined as T;

  const text = await res.text();
  const json: unknown = text ? safeParse(text) : undefined;

  if (!res.ok) {
    const err = (json as ErrorBody | undefined)?.error;
    const { code, message, ...rest } = err ?? {};
    throw new ApiError(
      res.status,
      typeof code === 'string' ? code : 'HTTP_' + res.status,
      typeof message === 'string' ? message : res.statusText,
      rest,
    );
  }
  return json as T;
}

function safeParse(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}
