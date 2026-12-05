import { wsUrl, refreshOnce } from '@/api/client';
import type { RealtimeEvent } from '@/api/types';
import { useAuth } from '@/store/auth';

type Listener = (e: RealtimeEvent) => void;
type StatusListener = (connected: boolean) => void;

const MAX_BACKOFF = 30_000;

/**
 * One WebSocket per signed-in session. Reconnects with exponential backoff + jitter and
 * tells listeners when it (re)connects so they can re-fetch what they may have missed.
 */
class RealtimeClient {
  private ws: WebSocket | null = null;
  private listeners = new Set<Listener>();
  private statusListeners = new Set<StatusListener>();
  private attempt = 0;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private pingTimer: ReturnType<typeof setInterval> | null = null;
  private wanted = false;
  connected = false;

  start() {
    this.wanted = true;
    if (!this.ws) this.connect();
  }

  stop() {
    this.wanted = false;
    this.clearTimers();
    this.ws?.close();
    this.ws = null;
    this.setConnected(false);
  }

  /** Force a fresh connection (e.g. app came back to foreground). */
  kick() {
    if (!this.wanted) return;
    if (this.ws && this.connected) return;
    this.clearTimers();
    this.ws?.close();
    this.ws = null;
    this.attempt = 0;
    this.connect();
  }

  subscribe(l: Listener): () => void {
    this.listeners.add(l);
    return () => this.listeners.delete(l);
  }

  onStatus(l: StatusListener): () => void {
    this.statusListeners.add(l);
    return () => this.statusListeners.delete(l);
  }

  private connect() {
    const token = useAuth.getState().accessToken;
    if (!token || !this.wanted) return;
    const ws = new WebSocket(wsUrl(token));
    this.ws = ws;
    let opened = false;

    ws.onopen = () => {
      opened = true;
      this.attempt = 0;
      this.setConnected(true);
      this.pingTimer = setInterval(() => this.send({ type: 'ping' }), 25_000);
    };
    ws.onmessage = (msg) => {
      try {
        const e = JSON.parse(String(msg.data)) as RealtimeEvent;
        if (e.type === 'pong') return;
        this.listeners.forEach((l) => l(e));
      } catch {
        // ignore malformed frames
      }
    };
    ws.onclose = () => {
      if (this.ws !== ws) return;
      this.ws = null;
      this.clearTimers();
      this.setConnected(false);
      if (!this.wanted) return;
      // Never opened: the access token may have expired, so refresh before retrying.
      if (!opened) void refreshOnce();
      this.scheduleReconnect();
    };
    ws.onerror = () => {
      // onclose follows
    };
  }

  private scheduleReconnect() {
    const base = Math.min(MAX_BACKOFF, 1000 * 2 ** this.attempt);
    const delay = base / 2 + Math.random() * (base / 2);
    this.attempt += 1;
    this.timer = setTimeout(() => this.connect(), delay);
  }

  private send(obj: unknown) {
    if (this.ws?.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify(obj));
  }

  private clearTimers() {
    if (this.timer) clearTimeout(this.timer);
    if (this.pingTimer) clearInterval(this.pingTimer);
    this.timer = null;
    this.pingTimer = null;
  }

  private setConnected(c: boolean) {
    if (this.connected === c) return;
    this.connected = c;
    this.statusListeners.forEach((l) => l(c));
  }
}

export const realtime = new RealtimeClient();
