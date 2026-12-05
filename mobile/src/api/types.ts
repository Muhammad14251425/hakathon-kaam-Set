// Hand-written to match the API contract in docs/PLAN.md exactly.

export type Role = 'customer' | 'worker';
export type RequestStatus =
  | 'open'
  | 'receiving_offers'
  | 'accepted'
  | 'in_progress'
  | 'completed'
  | 'rated'
  | 'expired'
  | 'cancelled';
export type OfferStatus = 'active' | 'withdrawn' | 'accepted' | 'closed';
export type WhenSlot = 'now' | 'this_evening' | 'tomorrow';
export type RadiusKm = 1 | 3 | 5;
export type TradeSlug = 'ac' | 'plumber' | 'electrician' | 'mechanic' | 'carpenter' | 'painter';
export type MediaKind = 'voice' | 'image' | 'video';

export type Page<T> = { items: T[]; next_cursor: string | null };

export type User = { id: string; phone: string; name: string | null; created_at: string };
export type Trade = { id: number; slug: TradeSlug; name: string };

export type Estimate = {
  trade_slug: TradeSlug;
  issue: string;
  likely_cause: string;
  usual_job: string;
  price_min_pkr: number;
  price_max_pkr: number;
  duration_text: string;
  confidence: number;
};

export type WorkerProfile = {
  user_id: string;
  trade_slug: TradeSlug;
  trade_name: string;
  cnic: string | null;
  experience_years: number | null;
  bio: string | null;
  base_lat: number;
  base_lng: number;
  base_area_name: string;
  work_radius_km: RadiusKm;
  is_online: boolean;
  thumbs_up: number;
  thumbs_down: number;
  jobs_completed: number;
  pct_positive: number | null;
};

export type WorkerPublic = {
  id: string;
  name: string | null;
  trade_slug: TradeSlug;
  trade_name: string;
  thumbs_up: number;
  thumbs_down: number;
  pct_positive: number | null;
  jobs_completed: number;
  experience_years: number | null;
};

export type Offer = {
  id: string;
  request_id: string;
  worker: WorkerPublic;
  price_pkr: number;
  eta_minutes: number;
  voice_url: string | null;
  note: string | null;
  status: OfferStatus;
  distance_km: number;
  best_match_score: number;
  is_best_match: boolean;
  created_at: string;
  updated_at: string;
};

export type Rating = { is_positive: boolean; tags: string[]; comment: string | null };

export type JobRequest = {
  id: string;
  status: RequestStatus;
  trade_slug: TradeSlug;
  trade_name: string;
  description: string | null;
  voice_url: string | null;
  media_urls: string[];
  lat: number;
  lng: number;
  address_text: string;
  area_name: string;
  search_radius_km: RadiusKm;
  when_slot: WhenSlot;
  ai_estimate: Estimate | null;
  ai_intake: AiIntake | null;
  offers: Offer[];
  accepted_offer: Offer | null;
  accepted_worker_phone: string | null;
  start_code: string | null;
  rating: Rating | null;
  created_at: string;
  accepted_at: string | null;
  started_at: string | null;
  completed_at: string | null;
};

export type CreatedRequest = JobRequest & { dispatched_count: number };

export type RequestSummary = {
  id: string;
  status: RequestStatus;
  trade_slug: TradeSlug;
  trade_name: string;
  area_name: string;
  description: string | null;
  offer_count: number;
  accepted_price_pkr: number | null;
  worker_name: string | null;
  created_at: string;
};

export type MyOffer = {
  id: string;
  price_pkr: number;
  eta_minutes: number;
  note: string | null;
  voice_url: string | null;
  status: OfferStatus;
};

export type FeedItem = {
  id: string;
  status: RequestStatus;
  trade_slug: TradeSlug;
  trade_name: string;
  description: string | null;
  voice_url: string | null;
  media_urls: string[];
  area_name: string;
  distance_km: number;
  when_slot: WhenSlot;
  ai_estimate: Estimate | null;
  ai_intake: AiIntake | null;
  created_at: string;
  my_offer: MyOffer | null;
};

export type WorkerJob = {
  id: string;
  status: RequestStatus;
  trade_slug: TradeSlug;
  trade_name: string;
  description: string | null;
  voice_url: string | null;
  lat: number;
  lng: number;
  address_text: string;
  area_name: string;
  customer_first_name: string | null;
  customer_phone: string;
  price_pkr: number;
  eta_minutes: number;
  accepted_at: string | null;
  started_at: string | null;
  completed_at: string | null;
  rating: { is_positive: boolean; tags: string[] } | null;
};

export type WorkerJobsPage = Page<WorkerJob> & {
  month_earnings_pkr: number;
  month_jobs: number;
  pct_positive: number | null;
};

// ---- request bodies ----

export type AuthResponse = {
  access_token: string;
  refresh_token: string;
  user: User;
  roles: Role[];
};
export type TokenPair = { access_token: string; refresh_token: string };
export type Me = { user: User; roles: Role[]; worker_profile: WorkerProfile | null };

export type WorkerProfileInput = {
  trade_slug: TradeSlug;
  name?: string;
  cnic?: string | null;
  experience_years?: number | null;
  bio?: string | null;
  base_lat: number;
  base_lng: number;
  base_area_name: string;
  work_radius_km: RadiusKm;
};

export type PresignResponse = { key: string; upload_url: string; expires_in: number };

export type EstimateInput = {
  trade_hint?: TradeSlug;
  text?: string;
  voice_key?: string;
  media_keys: string[];
};

export type PreviewCount = {
  counts: Record<'1' | '3' | '5', number>;
  workers: { lat: number; lng: number }[];
};

export type CreateRequestInput = {
  trade_slug: TradeSlug;
  description?: string;
  voice_key?: string;
  media_keys: string[];
  lat: number;
  lng: number;
  address_text: string;
  area_name: string;
  search_radius_km: RadiusKm;
  when_slot: WhenSlot;
  ai_estimate?: Estimate;
  ai_intake?: AiIntake;
};

export type OfferInput = {
  price_pkr: number;
  eta_minutes: number;
  voice_key?: string;
  note?: string;
};

export type RatingInput = { is_positive: boolean; tags: string[]; comment?: string };

export type WorkerLocation = { lat: number; lng: number; updated_at: string };

// ---- realtime ----

export type RealtimeEvent =
  | { type: 'request.new'; data: FeedItem }
  | { type: 'request.cancelled'; data: { request_id: string } }
  | { type: 'offer.new'; data: Offer }
  | { type: 'offer.updated'; data: Offer }
  | { type: 'offer.withdrawn'; data: { request_id: string; offer_id: string } }
  | { type: 'offer.accepted'; data: WorkerJob }
  | { type: 'offer.closed'; data: { request_id: string; offer_id: string } }
  | { type: 'request.status'; data: { request_id: string; status: RequestStatus } }
  | {
      type: 'worker.location';
      data: { request_id: string; lat: number; lng: number; updated_at: string };
    }
  | { type: 'pong'; data?: undefined };

export const POSITIVE_TAGS = [
  'on_time',
  'fair_price',
  'clean_work',
  'polite',
  'fixed_first_time',
] as const;
export const NEGATIVE_TAGS = ['late', 'overcharged', 'messy', 'rude', 'not_fixed'] as const;
export const TRADE_SLUGS: TradeSlug[] = [
  'ac',
  'plumber',
  'electrician',
  'mechanic',
  'carpenter',
  'painter',
];

// ---- AI problem intake (docs/AI_INTAKE.md) ----

export type AiCategory = TradeSlug | 'unsupported';
export type MediaRef = { type: 'image' | 'audio'; key: string };
export type IntakeTurn = { role: 'customer' | 'assistant'; text: string | null; media: MediaRef[] };

export type Problem = {
  title: string;
  problem_statement: string;
  customer_facing_summary: string;
  category: AiCategory;
  issue_type: string;
  observations: string[];
  possible_causes: { cause: string; likelihood: 'more_likely' | 'possible' | 'less_likely' }[];
  complexity_level: 1 | 2 | 3 | 4;
  complexity_reason: string;
  confidence: 'low' | 'medium' | 'high';
  safety_flag: 'none' | 'warning';
  safety_note: string | null;
  open_questions: string[];
  media_notes: string | null;
};

export type PriceTier = {
  level: 1 | 2 | 3 | 4;
  label: string;
  price_min: number | null;
  price_max: number | null;
  currency: 'PKR';
  mode: 'fixed_range' | 'request_quote';
  disclaimer: string;
};

export type AiIntake = { problem: Problem; price_tier: PriceTier };

export type IntakeInput = {
  category_hint: TradeSlug | null;
  history: IntakeTurn[];
  new_turn: { text: string | null; image_keys: string[]; voice_key: string | null };
  clarification_rounds_used: number;
};

export type IntakeResponse =
  | {
      status: 'needs_clarification';
      transcript: string | null;
      question: string;
      quick_replies: string[];
      accepts: ('text' | 'voice' | 'image')[];
      suggest_image: boolean;
    }
  | {
      status: 'ready_for_confirmation';
      transcript: string | null;
      problem: Problem;
      price_tier: PriceTier;
    };

export type ConfirmInput = {
  problem: Problem;
  customer_action: 'agree' | 'edit' | 'disagree_level';
  edited_text: string | null;
  customer_note: string | null;
};

export type ConfirmResponse =
  | { status: 'confirmed'; final_problem: Problem; price_tier: PriceTier }
  | {
      status: 'ready_for_confirmation';
      problem: Problem;
      price_tier: PriceTier;
      explanation: string | null;
    };
