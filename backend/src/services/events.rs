//! Fan-out helpers that combine realtime events and push notifications for status changes.
//! Always called after the database transaction has committed.

use serde_json::json;
use uuid::Uuid;

use crate::{
    db,
    models::RequestStatus,
    services::{push::Audience, realtime::Event},
    state::AppState,
};

fn status_event(request_id: Uuid, status: RequestStatus) -> Event {
    Event::RequestStatus { request_id, status }
}

/// A request was cancelled or expired.
///
/// Customer and accepted worker get `request.status`; every other notified worker gets
/// `request.status` and, for a cancellation, `request.cancelled`.
pub async fn request_ended(
    st: &AppState,
    request_id: Uuid,
    customer_id: Uuid,
    accepted_worker: Option<Uuid>,
    status: RequestStatus,
) {
    st.realtime
        .publish(customer_id, status_event(request_id, status))
        .await;
    if let Some(w) = accepted_worker {
        st.realtime
            .publish(w, status_event(request_id, status))
            .await;
        st.push
            .notify(
                &st.db,
                w,
                Audience::Worker,
                "Job cancelled",
                "The customer cancelled this job",
                json!({"type": "request.status", "request_id": request_id, "status": status}),
            )
            .await;
    }
    let workers = match db::requests::dispatched_workers(st, request_id).await {
        Ok(w) => w,
        Err(e) => {
            tracing::warn!(error = %e, "loading dispatched workers");
            return;
        }
    };
    for w in workers.into_iter().filter(|w| Some(*w) != accepted_worker) {
        if status == RequestStatus::Cancelled {
            st.realtime
                .publish(w, Event::RequestCancelled { request_id })
                .await;
        }
        st.realtime
            .publish(w, status_event(request_id, status))
            .await;
    }
}

/// Status change on an accepted job (accepted / in_progress / completed / rated / cancelled):
/// tell both sides, and push the customer for in_progress / completed.
pub async fn job_status(
    st: &AppState,
    request_id: Uuid,
    customer_id: Uuid,
    worker_id: Uuid,
    status: RequestStatus,
) {
    st.realtime
        .publish(customer_id, status_event(request_id, status))
        .await;
    st.realtime
        .publish(worker_id, status_event(request_id, status))
        .await;
    let push = match status {
        RequestStatus::InProgress => Some(("Work started", "Your worker has started the job")),
        RequestStatus::Completed => Some((
            "Work done",
            "Your worker marked the job done. Please rate them",
        )),
        _ => None,
    };
    if let Some((title, body)) = push {
        st.push
            .notify(
                &st.db,
                customer_id,
                Audience::Customer,
                title,
                body,
                json!({"type": "request.status", "request_id": request_id, "status": status}),
            )
            .await;
    }
}
