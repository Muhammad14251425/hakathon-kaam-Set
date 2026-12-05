//! The job request state machine. Every status change goes through [`next`].

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "request_status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum RequestStatus {
    Open,
    ReceivingOffers,
    Accepted,
    InProgress,
    Completed,
    Rated,
    Expired,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type, ToSchema)]
#[sqlx(type_name = "offer_status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum OfferStatus {
    Active,
    Withdrawn,
    Accepted,
    Closed,
}

/// Something that wants to change a request's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    /// The first offer arrived.
    FirstOffer,
    /// No offers after 2 min: widen the radius (status stays `open`).
    ExpandRadius,
    /// Background expiry.
    Expire,
    /// The customer cancels (before or after accepting).
    CustomerCancel,
    /// The accepted worker cancels.
    WorkerCancel,
    /// The customer accepts an offer.
    Accept,
    /// The worker entered the correct start code.
    Start,
    /// The worker marked the job done.
    Complete,
    /// The customer rated the job.
    Rate,
}

impl RequestStatus {
    pub const ALL: [RequestStatus; 8] = [
        RequestStatus::Open,
        RequestStatus::ReceivingOffers,
        RequestStatus::Accepted,
        RequestStatus::InProgress,
        RequestStatus::Completed,
        RequestStatus::Rated,
        RequestStatus::Expired,
        RequestStatus::Cancelled,
    ];

    /// Workers can send, edit or withdraw offers only in these states.
    pub fn accepts_offers(self) -> bool {
        matches!(self, RequestStatus::Open | RequestStatus::ReceivingOffers)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            RequestStatus::Open => "open",
            RequestStatus::ReceivingOffers => "receiving_offers",
            RequestStatus::Accepted => "accepted",
            RequestStatus::InProgress => "in_progress",
            RequestStatus::Completed => "completed",
            RequestStatus::Rated => "rated",
            RequestStatus::Expired => "expired",
            RequestStatus::Cancelled => "cancelled",
        }
    }
}

impl Transition {
    pub const ALL: [Transition; 9] = [
        Transition::FirstOffer,
        Transition::ExpandRadius,
        Transition::Expire,
        Transition::CustomerCancel,
        Transition::WorkerCancel,
        Transition::Accept,
        Transition::Start,
        Transition::Complete,
        Transition::Rate,
    ];
}

/// The status after applying `t` to `from`, or `None` if the change is not allowed.
pub fn target(from: RequestStatus, t: Transition) -> Option<RequestStatus> {
    use RequestStatus as S;
    use Transition as T;
    match (from, t) {
        (S::Open, T::FirstOffer) => Some(S::ReceivingOffers),
        (S::Open, T::ExpandRadius) => Some(S::Open),
        (S::Open | S::ReceivingOffers, T::Expire) => Some(S::Expired),
        (S::Open | S::ReceivingOffers | S::Accepted, T::CustomerCancel) => Some(S::Cancelled),
        (S::Accepted, T::WorkerCancel) => Some(S::Cancelled),
        (S::ReceivingOffers, T::Accept) => Some(S::Accepted),
        (S::Accepted, T::Start) => Some(S::InProgress),
        (S::InProgress, T::Complete) => Some(S::Completed),
        (S::Completed, T::Rate) => Some(S::Rated),
        _ => None,
    }
}

/// Like [`target`], but returns `409 INVALID_STATE` for a blocked change.
pub fn next(from: RequestStatus, t: Transition) -> Result<RequestStatus, AppError> {
    target(from, t).ok_or_else(|| {
        AppError::InvalidState(format!(
            "cannot {} a request that is {}",
            verb(t),
            from.as_str()
        ))
    })
}

fn verb(t: Transition) -> &'static str {
    match t {
        Transition::FirstOffer => "send an offer to",
        Transition::ExpandRadius => "expand",
        Transition::Expire => "expire",
        Transition::CustomerCancel | Transition::WorkerCancel => "cancel",
        Transition::Accept => "accept an offer on",
        Transition::Start => "start",
        Transition::Complete => "complete",
        Transition::Rate => "rate",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RequestStatus as S;
    use Transition as T;

    /// The complete list of allowed changes from the spec.
    const ALLOWED: &[(S, T, S)] = &[
        (S::Open, T::FirstOffer, S::ReceivingOffers),
        (S::Open, T::ExpandRadius, S::Open),
        (S::Open, T::Expire, S::Expired),
        (S::ReceivingOffers, T::Expire, S::Expired),
        (S::Open, T::CustomerCancel, S::Cancelled),
        (S::ReceivingOffers, T::CustomerCancel, S::Cancelled),
        (S::ReceivingOffers, T::Accept, S::Accepted),
        (S::Accepted, T::Start, S::InProgress),
        (S::Accepted, T::CustomerCancel, S::Cancelled),
        (S::Accepted, T::WorkerCancel, S::Cancelled),
        (S::InProgress, T::Complete, S::Completed),
        (S::Completed, T::Rate, S::Rated),
    ];

    #[test]
    fn every_allowed_transition() {
        for &(from, t, to) in ALLOWED {
            assert_eq!(next(from, t).ok(), Some(to), "{from:?} --{t:?}--> {to:?}");
        }
    }

    #[test]
    fn every_other_transition_is_blocked_with_invalid_state() {
        let mut blocked = 0;
        for from in S::ALL {
            for t in T::ALL {
                if ALLOWED.iter().any(|&(f, tt, _)| f == from && tt == t) {
                    continue;
                }
                blocked += 1;
                match next(from, t) {
                    Err(AppError::InvalidState(_)) => {}
                    other => panic!("{from:?} --{t:?}--> should be blocked, got {other:?}"),
                }
            }
        }
        // 8 statuses x 9 transitions - 12 allowed.
        assert_eq!(blocked, 8 * 9 - ALLOWED.len());
    }

    #[test]
    fn terminal_states_allow_nothing() {
        for from in [S::Rated, S::Expired, S::Cancelled] {
            for t in T::ALL {
                assert!(target(from, t).is_none(), "{from:?} {t:?}");
            }
        }
    }

    #[test]
    fn offers_only_while_open() {
        for s in S::ALL {
            assert_eq!(
                s.accepts_offers(),
                matches!(s, S::Open | S::ReceivingOffers),
                "{s:?}"
            );
        }
    }

    #[test]
    fn invalid_state_maps_to_409() {
        let err = next(S::Rated, T::Accept).expect_err("blocked");
        let (status, code) = err.status_and_code();
        assert_eq!(status.as_u16(), 409);
        assert_eq!(code, "INVALID_STATE");
    }
}
