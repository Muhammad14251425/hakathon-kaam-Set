import { useQueryClient, type InfiniteData } from '@tanstack/react-query';
import { router } from 'expo-router';
import { useEffect, useState } from 'react';
import { AppState } from 'react-native';

import { qk } from '@/api/hooks';
import type { FeedItem, Page, RealtimeEvent, WorkerLocation } from '@/api/types';
import { useAuth } from '@/store/auth';
import { realtime } from './socket';

type FeedData = InfiniteData<Page<FeedItem>, string | null>;

/** Mount once at the root. Keeps the socket alive while signed in and maps events onto the query cache. */
export function useRealtimeBridge() {
  const qc = useQueryClient();
  const token = useAuth((s) => s.accessToken);
  const signedIn = !!token;

  useEffect(() => {
    if (!signedIn) {
      realtime.stop();
      return;
    }
    realtime.start();

    const patchFeed = (fn: (items: FeedItem[]) => FeedItem[]) =>
      qc.setQueryData<FeedData>(qk.feed, (d) =>
        d ? { ...d, pages: d.pages.map((p) => ({ ...p, items: fn(p.items) })) } : d,
      );

    const offEvent = realtime.subscribe((e: RealtimeEvent) => {
      switch (e.type) {
        case 'request.new':
          patchFeed((items) => [e.data, ...items.filter((i) => i.id !== e.data.id)]);
          void qc.invalidateQueries({ queryKey: qk.feed });
          break;
        case 'request.cancelled':
          patchFeed((items) => items.filter((i) => i.id !== e.data.request_id));
          break;
        case 'offer.new':
        case 'offer.updated':
        case 'offer.withdrawn': {
          const requestId = 'request_id' in e.data ? e.data.request_id : '';
          // Re-fetch so best-match flags and sort order come from the server.
          void qc.invalidateQueries({ queryKey: qk.request(requestId) });
          void qc.invalidateQueries({ queryKey: qk.myRequests });
          break;
        }
        case 'offer.accepted':
          qc.setQueryData(qk.workerJob(e.data.id), e.data);
          patchFeed((items) => items.filter((i) => i.id !== e.data.id));
          void qc.invalidateQueries({ queryKey: qk.workerJobs });
          if (useAuth.getState().activeRole === 'worker') {
            router.push({ pathname: '/worker/job/[id]', params: { id: e.data.id } });
          }
          break;
        case 'offer.closed':
          patchFeed((items) =>
            items.map((i) =>
              i.id === e.data.request_id && i.my_offer
                ? { ...i, my_offer: { ...i.my_offer, status: 'closed' } }
                : i,
            ),
          );
          break;
        case 'request.status':
          void qc.invalidateQueries({ queryKey: qk.request(e.data.request_id) });
          void qc.invalidateQueries({ queryKey: qk.workerJob(e.data.request_id) });
          void qc.invalidateQueries({ queryKey: qk.myRequests });
          void qc.invalidateQueries({ queryKey: qk.workerJobs });
          break;
        case 'worker.location':
          qc.setQueryData<WorkerLocation>(qk.workerLocation(e.data.request_id), {
            lat: e.data.lat,
            lng: e.data.lng,
            updated_at: e.data.updated_at,
          });
          break;
        default:
          break;
      }
    });

    // After a reconnect we may have missed events: re-fetch everything active.
    let first = true;
    const offStatus = realtime.onStatus((connected) => {
      if (!connected) return;
      if (first) {
        first = false;
        return;
      }
      void qc.invalidateQueries();
    });

    const appSub = AppState.addEventListener('change', (s) => {
      if (s === 'active') realtime.kick();
    });

    return () => {
      offEvent();
      offStatus();
      appSub.remove();
    };
  }, [signedIn, qc]);
}

export function useRealtimeConnected(): boolean {
  const [c, setC] = useState(realtime.connected);
  useEffect(() => realtime.onStatus(setC), []);
  return c;
}
