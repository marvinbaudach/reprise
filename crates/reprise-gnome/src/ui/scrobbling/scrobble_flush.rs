//! Draining the durable queue into the transport.
//!
//! A listen the service refuses for good must not hold back the newer ones
//! behind it. When a batch of more than one listen comes back `Rejected`, the
//! batch is split in halves, down to single listens, so the accepted parts go
//! out and only the refused listen is *quarantined*: it stays in the database,
//! is never resubmitted, and is logged by row id. Only `Rejected` splits; any
//! other answer (an expired token, a network failure, a 5xx, 408 or 429) ends
//! the drain at once so the worker handles it as it always did.

use reprise_core::db::Db;
use reprise_core::scrobbling::{
    self, Listen, ScrobbleProvider, ScrobblerTransport, TransportError,
};

/// The extra requests one drain may spend on finding refused listens. One refused
/// listen in a full batch of 1000 costs at most 2 * 10 of them. When the budget
/// runs out the drain ends with the refusal it was working on; what it already
/// acknowledged or quarantined stays, so the next drain starts further along.
pub(super) const MAX_ISOLATION_REQUESTS: usize = 64;

#[derive(Debug, thiserror::Error)]
pub(super) enum FlushError {
    #[error("queue error: {0}")]
    Queue(#[from] scrobbling::QueueError),
    #[error("transport error: {0}")]
    Transport(#[from] TransportError),
    #[error("durable queue returned a row without its local id")]
    MissingQueueId,
}

struct Drain<'a, T: ScrobblerTransport + ?Sized> {
    db: &'a Db,
    provider: ScrobbleProvider,
    transport: &'a T,
    credential: &'a str,
    isolation_budget: usize,
}

pub(super) fn flush_pending<T: ScrobblerTransport + ?Sized>(
    db: &Db,
    provider: ScrobbleProvider,
    transport: &T,
    credential: &str,
) -> Result<usize, FlushError> {
    let request_limit = match provider {
        ScrobbleProvider::ListenBrainz => 1_000,
    };
    let mut drain = Drain {
        db,
        provider,
        transport,
        credential,
        isolation_budget: MAX_ISOLATION_REQUESTS,
    };
    loop {
        let listens = scrobbling::pending_for(db, provider, request_limit)?;
        if listens.is_empty() {
            return scrobbling::pending_count_for(db, provider).map_err(FlushError::from);
        }
        let (valid, invalid): (Vec<Listen>, Vec<Listen>) = listens
            .into_iter()
            .partition(|listen| listen.track.validate().is_ok());
        for listen in &invalid {
            drain.quarantine(listen, "invalid_metadata", None)?;
        }
        if valid.is_empty() {
            continue;
        }
        match transport.submit(credential, &valid) {
            Ok(()) => drain.acknowledge(&valid)?,
            Err(error) => drain.refused(&valid, error)?,
        }
    }
}

impl<T: ScrobblerTransport + ?Sized> Drain<'_, T> {
    /// Handles a failed submission of `listens`: a refusal is isolated, every
    /// other failure is handed back unchanged.
    fn refused(&mut self, listens: &[Listen], error: TransportError) -> Result<(), FlushError> {
        match (listens, error) {
            (
                [single],
                error @ (TransportError::Rejected { .. } | TransportError::InvalidMetadata(_)),
            ) => self.quarantine(single, error.kind(), error.status()),
            ([_, _, ..], TransportError::Rejected { status, reason }) => {
                self.isolate(listens, TransportError::Rejected { status, reason })
            }
            (_, error) => Err(error.into()),
        }
    }

    /// Splits a refused batch in halves and submits each. `refusal` is what the
    /// batch as a whole was answered with, returned when the budget is spent.
    fn isolate(&mut self, listens: &[Listen], refusal: TransportError) -> Result<(), FlushError> {
        let (head, tail) = listens.split_at(listens.len() / 2);
        for half in [head, tail] {
            if self.isolation_budget == 0 {
                return Err(refusal.into());
            }
            self.isolation_budget -= 1;
            match self.transport.submit(self.credential, half) {
                Ok(()) => self.acknowledge(half)?,
                Err(error) => self.refused(half, error)?,
            }
        }
        Ok(())
    }

    fn acknowledge(&self, listens: &[Listen]) -> Result<(), FlushError> {
        let ids = row_ids(listens)?;
        scrobbling::acknowledge_for(self.db, self.provider, &ids)?;
        Ok(())
    }

    fn quarantine(
        &self,
        listen: &Listen,
        kind: &'static str,
        status: Option<u16>,
    ) -> Result<(), FlushError> {
        let id = listen.id.ok_or(FlushError::MissingQueueId)?;
        scrobbling::quarantine_for(self.db, self.provider, id)?;
        tracing::warn!(
            row_id = id,
            kind,
            status,
            "quarantined a refused listen; it stays in the queue and is not resubmitted"
        );
        Ok(())
    }
}

fn row_ids(listens: &[Listen]) -> Result<Vec<i64>, FlushError> {
    listens
        .iter()
        .map(|listen| listen.id.ok_or(FlushError::MissingQueueId))
        .collect()
}
