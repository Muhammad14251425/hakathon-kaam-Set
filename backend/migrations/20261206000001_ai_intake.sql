-- Confirmed AI problem intake ({problem, price_tier}); null for manual requests.
alter table job_requests add column ai_intake jsonb;
