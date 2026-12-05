import {
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
  type InfiniteData,
} from '@tanstack/react-query';

import { useAuth } from '@/store/auth';
import { api } from './client';
import type {
  AuthResponse,
  ConfirmInput,
  ConfirmResponse,
  IntakeInput,
  IntakeResponse,
  CreateRequestInput,
  CreatedRequest,
  Estimate,
  EstimateInput,
  FeedItem,
  JobRequest,
  Me,
  MyOffer,
  OfferInput,
  Page,
  PreviewCount,
  RatingInput,
  RequestSummary,
  Role,
  Trade,
  TradeSlug,
  User,
  WorkerJob,
  WorkerJobsPage,
  WorkerLocation,
  WorkerProfile,
  WorkerProfileInput,
  WorkerPublic,
} from './types';

export const qk = {
  me: ['me'] as const,
  trades: ['trades'] as const,
  myRequests: ['requests', 'mine'] as const,
  request: (id: string) => ['request', id] as const,
  workerLocation: (id: string) => ['worker-location', id] as const,
  previewCount: (trade: string, lat: number, lng: number) =>
    ['preview-count', trade, lat.toFixed(3), lng.toFixed(3)] as const,
  feed: ['worker', 'feed'] as const,
  workerJobs: ['worker', 'jobs'] as const,
  workerJob: (id: string) => ['worker', 'job', id] as const,
  workerPublic: (id: string) => ['workers', id] as const,
};

// ---------- auth ----------

export function useRequestOtp() {
  return useMutation({
    mutationFn: (phone: string) =>
      api<{ sent: boolean; expires_in: number }>('/auth/otp/request', {
        method: 'POST',
        body: { phone },
        auth: false,
      }),
  });
}

export function useVerifyOtp() {
  const signIn = useAuth((s) => s.signIn);
  return useMutation({
    mutationFn: (input: { phone: string; code: string }) =>
      api<AuthResponse>('/auth/otp/verify', { method: 'POST', body: input, auth: false }),
    onSuccess: (r) =>
      signIn({
        accessToken: r.access_token,
        refreshToken: r.refresh_token,
        user: r.user,
        roles: r.roles,
      }),
  });
}

export function useLogout() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async () => {
      const { refreshToken } = useAuth.getState();
      if (refreshToken) {
        await api<void>('/auth/logout', { method: 'POST', body: { refresh_token: refreshToken } })
          // Logging out must work offline too.
          .catch(() => undefined);
      }
    },
    onSettled: () => {
      useAuth.getState().signOut();
      qc.clear();
    },
  });
}

// ---------- me ----------

export function useMe() {
  const token = useAuth((s) => s.accessToken);
  const setUser = useAuth((s) => s.setUser);
  const setRoles = useAuth((s) => s.setRoles);
  return useQuery({
    queryKey: qk.me,
    enabled: !!token,
    queryFn: async () => {
      const me = await api<Me>('/me');
      setUser(me.user);
      setRoles(me.roles);
      return me;
    },
  });
}

export function useUpdateName() {
  const qc = useQueryClient();
  const setUser = useAuth((s) => s.setUser);
  return useMutation({
    mutationFn: (name: string) => api<User>('/me', { method: 'PATCH', body: { name } }),
    onSuccess: (user) => {
      setUser(user);
      void qc.invalidateQueries({ queryKey: qk.me });
    },
  });
}

export function registerPushToken(role: Role, expo_push_token: string) {
  return api<void>('/me/push-token', { method: 'POST', body: { role, expo_push_token } });
}

export function useTrades() {
  return useQuery({
    queryKey: qk.trades,
    queryFn: () => api<Trade[]>('/trades'),
    staleTime: Infinity,
  });
}

// ---------- worker profile ----------

export function useSaveWorkerProfile() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: WorkerProfileInput) =>
      api<WorkerProfile>('/worker/profile', { method: 'POST', body: input }),
    onSuccess: () => qc.invalidateQueries({ queryKey: qk.me }),
  });
}

export function useSetOnline() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: { is_online: boolean; lat?: number; lng?: number }) =>
      api<WorkerProfile>('/worker/status', { method: 'PATCH', body: input }),
    onSuccess: (profile) => {
      qc.setQueryData<Me>(qk.me, (me) => (me ? { ...me, worker_profile: profile } : me));
      void qc.invalidateQueries({ queryKey: qk.feed });
    },
  });
}

export function sendWorkerLocation(lat: number, lng: number) {
  return api<void>('/worker/location', { method: 'POST', body: { lat, lng } });
}

export function useWorkerPublic(id: string | undefined) {
  return useQuery({
    queryKey: qk.workerPublic(id ?? ''),
    enabled: !!id,
    queryFn: () => api<WorkerPublic>(`/workers/${id}`),
  });
}

// ---------- estimate / requests (customer) ----------

export function useEstimate() {
  return useMutation({
    mutationFn: (input: EstimateInput) =>
      api<Estimate>('/estimates', { method: 'POST', body: input }),
  });
}

export function usePreviewCount(trade: TradeSlug | undefined, lat?: number, lng?: number) {
  return useQuery({
    queryKey: qk.previewCount(trade ?? '', lat ?? 0, lng ?? 0),
    enabled: !!trade && lat !== undefined && lng !== undefined,
    queryFn: () =>
      api<PreviewCount>('/requests/preview-count', { query: { trade_slug: trade, lat, lng } }),
    refetchInterval: 30_000,
  });
}

export function useCreateRequest() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateRequestInput) =>
      api<CreatedRequest>('/requests', { method: 'POST', body: input }),
    onSuccess: (req) => {
      qc.setQueryData(qk.request(req.id), req);
      void qc.invalidateQueries({ queryKey: qk.myRequests });
    },
  });
}

export function useMyRequests() {
  const token = useAuth((s) => s.accessToken);
  return useInfiniteQuery({
    queryKey: qk.myRequests,
    enabled: !!token,
    initialPageParam: null as string | null,
    queryFn: ({ pageParam }) =>
      api<Page<RequestSummary>>('/requests/mine', { query: { cursor: pageParam, limit: 20 } }),
    getNextPageParam: (last) => last.next_cursor,
  });
}

export function useRequest(id: string | undefined, opts: { poll?: boolean } = {}) {
  return useQuery({
    queryKey: qk.request(id ?? ''),
    enabled: !!id,
    queryFn: () => api<JobRequest>(`/requests/${id}`),
    // Realtime keeps this fresh; polling is a slow safety net.
    refetchInterval: opts.poll ? 20_000 : false,
  });
}

function useRequestMutation<V>(fn: (v: V) => Promise<JobRequest>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: fn,
    onSuccess: (req) => {
      qc.setQueryData(qk.request(req.id), req);
      void qc.invalidateQueries({ queryKey: qk.myRequests });
    },
  });
}

export function useCancelRequest() {
  return useRequestMutation((id: string) =>
    api<JobRequest>(`/requests/${id}/cancel`, { method: 'POST' }),
  );
}

export function useAcceptOffer() {
  return useRequestMutation((v: { requestId: string; offerId: string }) =>
    api<JobRequest>(`/requests/${v.requestId}/accept`, {
      method: 'POST',
      body: { offer_id: v.offerId },
    }),
  );
}

export function useRate() {
  return useRequestMutation((v: { requestId: string; input: RatingInput }) =>
    api<JobRequest>(`/requests/${v.requestId}/rating`, { method: 'POST', body: v.input }),
  );
}

export function useWorkerLocation(requestId: string | undefined, enabled: boolean) {
  return useQuery({
    queryKey: qk.workerLocation(requestId ?? ''),
    enabled: !!requestId && enabled,
    queryFn: () => api<WorkerLocation | null>(`/requests/${requestId}/worker-location`),
    refetchInterval: 30_000,
  });
}

// ---------- worker feed / offers ----------

export function useFeed(enabled: boolean) {
  return useInfiniteQuery({
    queryKey: qk.feed,
    enabled,
    initialPageParam: null as string | null,
    queryFn: ({ pageParam }) =>
      api<Page<FeedItem>>('/worker/feed', { query: { cursor: pageParam, limit: 20 } }),
    getNextPageParam: (last) => last.next_cursor,
  });
}

type FeedData = InfiniteData<Page<FeedItem>, string | null>;

function patchFeed(
  qc: ReturnType<typeof useQueryClient>,
  fn: (items: FeedItem[]) => FeedItem[],
): void {
  qc.setQueryData<FeedData>(qk.feed, (d) =>
    d ? { ...d, pages: d.pages.map((p) => ({ ...p, items: fn(p.items) })) } : d,
  );
}

export function useSkipRequest() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api<void>(`/worker/requests/${id}/skip`, { method: 'POST' }),
    onMutate: (id) => patchFeed(qc, (items) => items.filter((i) => i.id !== id)),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.feed }),
  });
}

export function useSendOffer() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { requestId: string; offerId?: string; input: OfferInput }) =>
      v.offerId
        ? api<MyOffer>(`/worker/offers/${v.offerId}`, { method: 'PUT', body: v.input })
        : api<MyOffer>(`/worker/requests/${v.requestId}/offers`, { method: 'POST', body: v.input }),
    onSuccess: (offer, v) =>
      patchFeed(qc, (items) =>
        items.map((i) => (i.id === v.requestId ? { ...i, my_offer: offer } : i)),
      ),
  });
}

export function useWithdrawOffer() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (v: { requestId: string; offerId: string }) =>
      api<void>(`/worker/offers/${v.offerId}`, { method: 'DELETE' }),
    onSuccess: (_r, v) =>
      patchFeed(qc, (items) =>
        items.map((i) => (i.id === v.requestId ? { ...i, my_offer: null } : i)),
      ),
  });
}

export function useWorkerJobs(enabled = true) {
  return useInfiniteQuery({
    queryKey: qk.workerJobs,
    enabled,
    initialPageParam: null as string | null,
    queryFn: ({ pageParam }) =>
      api<WorkerJobsPage>('/worker/jobs', { query: { cursor: pageParam, limit: 20 } }),
    getNextPageParam: (last) => last.next_cursor,
  });
}

export function useWorkerJob(id: string | undefined) {
  return useQuery({
    queryKey: qk.workerJob(id ?? ''),
    enabled: !!id,
    queryFn: () => api<WorkerJob>(`/worker/jobs/${id}`),
  });
}

function useWorkerJobMutation<V>(fn: (v: V) => Promise<WorkerJob>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: fn,
    onSuccess: (job) => {
      qc.setQueryData(qk.workerJob(job.id), job);
      void qc.invalidateQueries({ queryKey: qk.workerJobs });
    },
  });
}

export function useStartJob() {
  return useWorkerJobMutation((v: { id: string; code: string }) =>
    api<WorkerJob>(`/worker/jobs/${v.id}/start`, { method: 'POST', body: { start_code: v.code } }),
  );
}

export function useCompleteJob() {
  return useWorkerJobMutation((id: string) =>
    api<WorkerJob>(`/worker/jobs/${id}/complete`, { method: 'POST' }),
  );
}

export function useWorkerCancelJob() {
  return useWorkerJobMutation((id: string) =>
    api<WorkerJob>(`/worker/jobs/${id}/cancel`, { method: 'POST' }),
  );
}

// ---------- AI problem intake ----------

export function useAiIntake() {
  return useMutation({
    mutationFn: (input: IntakeInput) =>
      api<IntakeResponse>('/ai/intake', { method: 'POST', body: input }),
  });
}

export function useAiConfirm() {
  return useMutation({
    mutationFn: (input: ConfirmInput) =>
      api<ConfirmResponse>('/ai/confirm', { method: 'POST', body: input }),
  });
}
