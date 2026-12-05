import * as SecureStore from 'expo-secure-store';
import { create } from 'zustand';

import type { Role, User } from '@/api/types';

const KEY = 'kaarigar.session.v1';

type Persisted = {
  accessToken: string;
  refreshToken: string;
  user: User;
  roles: Role[];
  activeRole: Role | null;
};

type AuthState = {
  hydrated: boolean;
  accessToken: string | null;
  refreshToken: string | null;
  user: User | null;
  roles: Role[];
  /** Which app the user is in. null = not chosen yet (first login). */
  activeRole: Role | null;
  hydrate: () => Promise<void>;
  signIn: (s: { accessToken: string; refreshToken: string; user: User; roles: Role[] }) => void;
  setTokens: (accessToken: string, refreshToken: string) => void;
  setUser: (user: User) => void;
  setRoles: (roles: Role[]) => void;
  setActiveRole: (role: Role) => void;
  signOut: () => void;
};

function persist(s: AuthState) {
  if (!s.accessToken || !s.refreshToken || !s.user) {
    void SecureStore.deleteItemAsync(KEY);
    return;
  }
  const data: Persisted = {
    accessToken: s.accessToken,
    refreshToken: s.refreshToken,
    user: s.user,
    roles: s.roles,
    activeRole: s.activeRole,
  };
  void SecureStore.setItemAsync(KEY, JSON.stringify(data));
}

export const useAuth = create<AuthState>((set, get) => ({
  hydrated: false,
  accessToken: null,
  refreshToken: null,
  user: null,
  roles: [],
  activeRole: null,

  hydrate: async () => {
    try {
      const raw = await SecureStore.getItemAsync(KEY);
      if (raw) {
        const p = JSON.parse(raw) as Persisted;
        set({ ...p, hydrated: true });
        return;
      }
    } catch {
      // corrupted store: start fresh
    }
    set({ hydrated: true });
  },

  signIn: ({ accessToken, refreshToken, user, roles }) => {
    // A returning user (has a name) goes straight to their last-used app; default customer.
    const activeRole: Role | null = user.name ? (get().activeRole ?? 'customer') : null;
    set({ accessToken, refreshToken, user, roles, activeRole });
    persist(get());
  },
  setTokens: (accessToken, refreshToken) => {
    set({ accessToken, refreshToken });
    persist(get());
  },
  setUser: (user) => {
    set({ user });
    persist(get());
  },
  setRoles: (roles) => {
    set({ roles });
    persist(get());
  },
  setActiveRole: (activeRole) => {
    set({ activeRole });
    persist(get());
  },
  signOut: () => {
    set({ accessToken: null, refreshToken: null, user: null, roles: [], activeRole: null });
    persist(get());
  },
}));
