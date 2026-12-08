//! Draining the durable queue into the transport.
//!
//! A listen the service refuses for good must not hold back the newer ones
//! behind it. When a batch of more than one listen comes back `Rejected`, the
//! batch is split in halves, down to single listens, so the accepted parts go
//! out and the refused listens can be *quarantined*: they stay in the database,
//! are never resubmitted, and are logged by row id. Only `Rejected` splits; any
//! other answer (an expired token, a network failure, a 5xx, 408 or 429) ends
//! the drain at once so the worker handles it as it always did.
//!
//! Refusals are quarantined only on evidence that the listens themselves are
//! at fault: at least one listen of the same top-level batch was accepted. A
//! refusal that hits every listen of a batch points at something app-wide (a
//! wrong clock, a payload regression, a proxy, a bad API root); then nothing is
//! quarantined and the refusal is returned, so every row stays queued.
//!
//! One exception: listens the user just released from quarantine
//! (`released`) are a request to try them again. A batch made only of
//! them that the service refuses whole is quarantined again and the drain
//! succeeds, because the user's retry is the evidence; a batch that also holds
//! fresh listens keeps the rule above.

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

/// A single listen the service refused, held back until the batch it belongs
/// to shows whether the listen or the whole app is at fault.
struct Suspect {
    id: i64,
    error: TransportError,
}

enum Answer {
    Accepted,
    Refused(TransportError),
}

struct Drain<'a, T: ScrobblerTransport + ?Sized> {
    db: &'a Db,
    provider: ScrobbleProvider,
    transport: &'a T,
    credential: &'a str,
    isolation_budget: usize,
    /// Queue ids of listens the user released from the set-aside state.
    released: &'a [i64],
    /// Listens of the current top-level batch the service accepted.
    accepted: usize,
    /// Single listens of the current top-level batch the service refused.
    suspects: Vec<Suspect>,
    /// Listens this drain set aside, for the summary line.
    quarantined: usize,
}

pub(super) fn flush_pending<T: ScrobblerTransport + ?Sized>(
    db: &Db,
    provider: ScrobbleProvider,
    transport: &T,
    credential: &str,
    released: &[i64],
) -> Result<usize, FlushError> {
    let mut drain = Drain {
        db,
        provider,
        transport,
        credential,
        isolation_budget: MAX_ISOLATION_REQUESTS,
        released,
        accepted: 0,
        suspects: Vec::new(),
        quarantined: 0,
    };
    let result = drain.run();
    drain.summarize();
    result
}

impl<T: ScrobblerTransport + ?Sized> Drain<'_, T> {
    fn run(&mut self) -> Result<usize, FlushError> {
        let request_limit = match self.provider {
            ScrobbleProvider::ListenBrainz => 1_000,
        };
        loop {
            let listens = scrobbling::pending_for(self.db, self.provider, request_limit)?;
            if listens.is_empty() {
                return scrobbling::pending_count_for(self.db, self.provider)
                    .map_err(FlushError::from);
            }
            // A row without a usable artist or title is bad data in that row
            // alone, whatever the service or the app is doing.
            let mut valid = Vec::with_capacity(listens.len());
            for listen in listens {
                match listen.track.validate() {
                    Ok(()) => valid.push(listen),
                    Err(error) => {
                        let id = listen.id.ok_or(FlushError::MissingQueueId)?;
                        self.quarantine(&Suspect {
                            id,
                            error: TransportError::InvalidMetadata(error),
                        })?;
                    }
                }
            }
            if !valid.is_empty() {
                self.submit_batch(&valid)?;
            }
        }
    }

    /// Submits one top-level batch and settles it: refusals are quarantined
    /// only when something in the batch was accepted.
    fn submit_batch(&mut self, listens: &[Listen]) -> Result<(), FlushError> {
        self.accepted = 0;
        self.suspects.clear();
        let outcome = match self.attempt(listens) {
            Ok(Answer::Accepted) => Ok(()),
            Ok(Answer::Refused(error)) => self.isolate_or_suspect(listens, error),
            Err(error) => Err(error),
        };
        let evidence = self.accepted > 0;
        // The user asked for these listens to be tried again; the service
        // refusing every one of them is the answer to that request, not a sign
        // that the connection is broken.
        let retried_only = !evidence && self.is_released(listens);
        match outcome {
            Ok(()) if evidence => self.quarantine_suspects(),
            Ok(()) if retried_only => match self.suspects.first().map(|s| s.error.clone()) {
                Some(refusal) => self.quarantine_all(listens, &refusal),
                None => Ok(()),
            },
            Err(FlushError::Transport(refusal @ TransportError::Rejected { .. }))
                if retried_only =>
            {
                self.quarantine_all(listens, &refusal)
            }
            Ok(()) => self.refuse_everything(),
            // `Rejected` leaves the isolation only when it gave up (budget spent
            // or the first split refused both halves). Whatever was accepted
            // proves the refused singles are at fault. Any other error says
            // nothing about them.
            Err(error @ FlushError::Transport(TransportError::Rejected { .. })) if evidence => {
                self.quarantine_suspects()?;
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    /// Whether every listen of the batch is one the user released.
    fn is_released(&self, listens: &[Listen]) -> bool {
        listens
            .iter()
            .all(|listen| listen.id.is_some_and(|id| self.released.contains(&id)))
    }

    /// Sets the whole batch aside again; the drain goes on without an error.
    fn quarantine_all(
        &mut self,
        listens: &[Listen],
        refusal: &TransportError,
    ) -> Result<(), FlushError> {
        self.suspects.clear();
        for listen in listens {
            let id = listen.id.ok_or(FlushError::MissingQueueId)?;
            self.quarantine(&Suspect {
                id,
                error: refusal.clone(),
            })?;
        }
        Ok(())
    }

    /// Nothing was accepted: the refusal is not about one listen. Keeps every
    /// row and hands back the first refusal, as an unisolated refusal always was.
    fn refuse_everything(&mut self) -> Result<(), FlushError> {
        match self.suspects.drain(..).next() {
            Some(suspect) => Err(suspect.error.into()),
            None => Ok(()),
        }
    }

    fn quarantine_suspects(&mut self) -> Result<(), FlushError> {
        for suspect in std::mem::take(&mut self.suspects) {
            self.quarantine(&suspect)?;
        }
        Ok(())
    }

    /// One request. A refusal is handed back as an answer; every other failure
    /// is an error and ends the drain.
    fn attempt(&mut self, listens: &[Listen]) -> Result<Answer, FlushError> {
        match self.transport.submit(self.credential, listens) {
            Ok(()) => {
                let ids = row_ids(listens)?;
                scrobbling::acknowledge_for(self.db, self.provider, &ids)?;
                self.accepted += listens.len();
                Ok(Answer::Accepted)
            }
            Err(error @ TransportError::Rejected { .. }) => Ok(Answer::Refused(error)),
            Err(error @ TransportError::InvalidMetadata(_)) if listens.len() == 1 => {
                Ok(Answer::Refused(error))
            }
            Err(error) => Err(error.into()),
        }
    }

    /// A single listen is noted as a suspect; a larger batch is split.
    fn isolate_or_suspect(
        &mut self,
        listens: &[Listen],
        refusal: TransportError,
    ) -> Result<(), FlushError> {
        match listens {
            [single] => {
                let id = single.id.ok_or(FlushError::MissingQueueId)?;
                self.suspects.push(Suspect { id, error: refusal });
                Ok(())
            }
            _ if matches!(refusal, TransportError::Rejected { .. }) => {
                self.isolate(listens, refusal)
            }
            // A whole batch the transport calls invalid is not a refusal to split.
            _ => Err(refusal.into()),
        }
    }

    /// Splits a refused batch in halves and submits each. `refusal` is what the
    /// batch as a whole was answered with, returned when the isolation gives up.
    fn isolate(&mut self, listens: &[Listen], refusal: TransportError) -> Result<(), FlushError> {
        let (head, tail) = listens.split_at(listens.len() / 2);
        let head_answer = self.spend(head, &refusal)?;
        let tail_answer = self.spend(tail, &refusal)?;
        if self.accepted == 0
            && matches!(head_answer, Answer::Refused(_))
            && matches!(tail_answer, Answer::Refused(_))
        {
            // Both halves refused and nothing went through: more splitting
            // would only spend requests on the same app-wide refusal.
            return Err(refusal.into());
        }
        for (half, answer) in [(head, head_answer), (tail, tail_answer)] {
            if let Answer::Refused(error) = answer {
                self.isolate_or_suspect(half, error)?;
            }
        }
        Ok(())
    }

    /// A budgeted request; with the budget spent the isolation gives up.
    fn spend(&mut self, half: &[Listen], refusal: &TransportError) -> Result<Answer, FlushError> {
        if self.isolation_budget == 0 {
            return Err(refusal.clone().into());
        }
        self.isolation_budget -= 1;
        self.attempt(half)
    }

    fn quarantine(&mut self, suspect: &Suspect) -> Result<(), FlushError> {
        scrobbling::quarantine_for(self.db, self.provider, suspect.id)?;
        self.quarantined += 1;
        tracing::warn!(
            queue_id = suspect.id,
            kind = suspect.error.kind(),
            status = suspect.error.status(),
            error = %suspect.error,
            "quarantined a refused listen; it stays in the queue and is not resubmitted"
        );
        Ok(())
    }

    /// One line per drain that set listens aside.
    fn summarize(&self) {
        if self.quarantined == 0 {
            return;
        }
        match scrobbling::quarantined_count_for(self.db, self.provider) {
            Ok(total) => tracing::warn!(
                count = self.quarantined,
                total,
                "quarantined refused listens in this drain"
            ),
            Err(error) => tracing::warn!(
                count = self.quarantined,
                %error,
                "quarantined refused listens in this drain"
            ),
        }
    }
}

fn row_ids(listens: &[Listen]) -> Result<Vec<i64>, FlushError> {
    listens
        .iter()
        .map(|listen| listen.id.ok_or(FlushError::MissingQueueId))
        .collect()
}
