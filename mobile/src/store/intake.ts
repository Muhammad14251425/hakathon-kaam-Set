import { create } from 'zustand';

import type { AiIntake } from '@/api/types';

/** The confirmed AI problem, handed from the AI chat to the "where and when" step. */
type IntakeDraft = {
  intake: AiIntake | null;
  voiceKey: string | null;
  imageKeys: string[];
  set: (d: { intake: AiIntake; voiceKey: string | null; imageKeys: string[] }) => void;
  clear: () => void;
};

export const useIntakeDraft = create<IntakeDraft>((set) => ({
  intake: null,
  voiceKey: null,
  imageKeys: [],
  set: (d) => set(d),
  clear: () => set({ intake: null, voiceKey: null, imageKeys: [] }),
}));
