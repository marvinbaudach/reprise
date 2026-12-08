//! Live scrobbling worker runtime. HTTP and queue draining stay on a
//! dedicated thread; only immutable status values cross back to GTK.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

use gtk4::glib;
use reprise_core::scrobbling::{ScrobbleProvider, ScrobblerTransport, TrackMetadata};

use super::scrobble_worker::{run_worker, WorkerCommand, WorkerConfig, WorkerCoordination};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::ui) enum ConnectionStatus {
    Disabled,
    Connecting,
    Connected {
        user_name: String,
        pending: usize,
        submitted: usize,
        /// Listens the service refused, kept but not resubmitted.
        set_aside: usize,
    },
    Offline {
        pending: usize,
        submitted: usize,
        set_aside: usize,
    },
    Unauthorized,
    Error {
        pending: usize,
        submitted: usize,
        set_aside: usize,
    },
}

impl ConnectionStatus {
    /// The `(pending, submitted, set_aside)` counts this status last reported.
    pub(in crate::ui) fn counts(&self) -> (usize, usize, usize) {
        match self {
            Self::Connected {
                pending,
                submitted,
                set_aside,
                ..
            }
            | Self::Offline {
                pending,
                submitted,
                set_aside,
            }
            | Self::Error {
                pending,
                submitted,
                set_aside,
            } => (*pending, *submitted, *set_aside),
            Self::Disabled | Self::Connecting | Self::Unauthorized => (0, 0, 0),
        }
    }
}

struct WorkerControl {
    sender: mpsc::Sender<WorkerCommand>,
    cancelled: Arc<AtomicBool>,
}

type StatusCallback = Rc<dyn Fn(ConnectionStatus)>;

pub(in crate::ui) struct ScrobbleRuntime {
    database_path: PathBuf,
    provider: ScrobbleProvider,
    service: &'static str,
    generation: Cell<u64>,
    active: Cell<bool>,
    command: RefCell<Option<WorkerControl>>,
    status: RefCell<ConnectionStatus>,
    subscribers: RefCell<Vec<StatusCallback>>,
    drain_lock: Arc<Mutex<()>>,
}

impl ScrobbleRuntime {
    pub(in crate::ui) fn new(
        database_path: PathBuf,
        provider: ScrobbleProvider,
        service: &'static str,
    ) -> Rc<Self> {
        Rc::new(Self {
            database_path,
            provider,
            service,
            generation: Cell::new(0),
            active: Cell::new(false),
            command: RefCell::new(None),
            status: RefCell::new(ConnectionStatus::Disabled),
            subscribers: RefCell::new(Vec::new()),
            drain_lock: Arc::new(Mutex::new(())),
        })
    }

    pub(in crate::ui) fn is_active(&self) -> bool {
        self.active.get()
    }

    pub(in crate::ui) fn status(&self) -> ConnectionStatus {
        self.status.borrow().clone()
    }

    pub(in crate::ui) fn subscribe(&self, callback: StatusCallback) {
        let status = self.status();
        callback(status);
        self.subscribers.borrow_mut().push(callback);
    }

    pub(in crate::ui) fn configure(
        self: &Rc<Self>,
        credential: String,
        transport: Box<dyn ScrobblerTransport>,
    ) {
        self.stop_worker();
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        self.active.set(true);
        self.set_status(&ConnectionStatus::Connecting);

        let (command_sender, command_receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let (status_sender, status_receiver) = async_channel::unbounded();
        self.command.borrow_mut().replace(WorkerControl {
            sender: command_sender,
            cancelled: cancelled.clone(),
        });
        let database_path = self.database_path.clone();
        let provider = self.provider;
        let service = self.service;
        let drain_lock = self.drain_lock.clone();
        std::thread::spawn(move || {
            run_worker(
                WorkerConfig {
                    database_path: &database_path,
                    provider,
                    service,
                    credential: &credential,
                    generation,
                },
                &command_receiver,
                &status_sender,
                transport.as_ref(),
                WorkerCoordination {
                    drain_lock: &drain_lock,
                    cancelled: &cancelled,
                },
            );
        });

        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok((message_generation, status)) = status_receiver.recv().await {
                let Some(runtime) = weak.upgrade() else {
                    break;
                };
                if status_is_current(runtime.generation.get(), message_generation) {
                    runtime.set_status(&status);
                }
            }
        });
    }

    pub(in crate::ui) fn disable(&self) {
        self.active.set(false);
        self.generation.set(self.generation.get().wrapping_add(1));
        self.stop_worker();
        self.set_status(&ConnectionStatus::Disabled);
    }

    pub(in crate::ui) fn playing_now(&self, track: TrackMetadata) {
        if !self.active.get() {
            return;
        }
        self.send(WorkerCommand::PlayingNow(track));
    }

    pub(in crate::ui) fn flush(&self) {
        if self.active.get() {
            self.send(WorkerCommand::Flush);
        }
    }

    /// The one failure the UI reports itself: the keyring could not be read,
    /// so no worker can be configured. Any worker is stopped and the generation
    /// bumped first, so a late worker message cannot overwrite the `Error`.
    pub(in crate::ui) fn mark_credentials_unavailable(&self, pending: usize, submitted: usize) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.stop_worker();
        self.set_status(&ConnectionStatus::Error {
            pending,
            submitted,
            set_aside: 0,
        });
    }

    /// Hands a command to the worker. A worker that is gone cannot look
    /// alive: the first failed send drops its control, publishes `Error` and
    /// warns; later commands find no worker and stay silent.
    fn send(&self, command: WorkerCommand) {
        let sender = self
            .command
            .borrow()
            .as_ref()
            .map(|control| control.sender.clone());
        let Some(sender) = sender else {
            return;
        };
        if sender.send(command).is_err() {
            self.command.borrow_mut().take();
            tracing::warn!(service = self.service, "scrobbling worker is unavailable");
            let (pending, submitted, set_aside) = self.status().counts();
            self.set_status(&ConnectionStatus::Error {
                pending,
                submitted,
                set_aside,
            });
        }
    }

    fn stop_worker(&self) {
        let control = self.command.borrow_mut().take();
        if let Some(control) = control {
            control.cancelled.store(true, Ordering::Release);
            let _ = control.sender.send(WorkerCommand::Stop);
        }
    }

    fn set_status(&self, status: &ConnectionStatus) {
        *self.status.borrow_mut() = status.clone();
        let callbacks = self.subscribers.borrow().clone();
        for callback in callbacks {
            callback(status.clone());
        }
    }
}

impl Drop for ScrobbleRuntime {
    fn drop(&mut self) {
        if let Some(control) = self.command.get_mut().take() {
            control.cancelled.store(true, Ordering::Release);
            let _ = control.sender.send(WorkerCommand::Stop);
        }
    }
}

fn status_is_current(current_generation: u64, message_generation: u64) -> bool {
    current_generation == message_generation
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_current_generation_may_update_visible_status() {
        assert!(status_is_current(7, 7));
        assert!(!status_is_current(7, 6));
        assert!(!status_is_current(7, 8));
    }

    #[test]
    fn an_unreadable_keyring_stops_the_worker_and_outranks_its_late_messages() {
        let runtime = ScrobbleRuntime::new(
            PathBuf::from("unused.db"),
            ScrobbleProvider::ListenBrainz,
            "ListenBrainz",
        );
        let (sender, receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        runtime.command.borrow_mut().replace(WorkerControl {
            sender,
            cancelled: cancelled.clone(),
        });
        runtime.generation.set(5);

        runtime.mark_credentials_unavailable(2, 7);

        assert_eq!(
            runtime.status(),
            ConnectionStatus::Error {
                pending: 2,
                submitted: 7,
                set_aside: 0
            }
        );
        assert!(cancelled.load(Ordering::Acquire));
        assert!(matches!(receiver.try_recv(), Ok(WorkerCommand::Stop)));
        assert!(runtime.command.borrow().is_none());
        // A message the old worker sent under generation 5 is now stale.
        assert!(!status_is_current(runtime.generation.get(), 5));
    }

    #[test]
    fn a_dead_worker_surfaces_an_error_status_once() {
        let runtime = ScrobbleRuntime::new(
            PathBuf::from("unused.db"),
            ScrobbleProvider::ListenBrainz,
            "ListenBrainz",
        );
        let (sender, receiver) = mpsc::channel();
        drop(receiver);
        runtime.command.borrow_mut().replace(WorkerControl {
            sender,
            cancelled: Arc::new(AtomicBool::new(false)),
        });
        runtime.active.set(true);
        runtime.set_status(&ConnectionStatus::Connected {
            user_name: "tester".to_string(),
            pending: 3,
            submitted: 5,
            set_aside: 1,
        });
        let published = Rc::new(RefCell::new(Vec::new()));
        let sink = published.clone();
        runtime.subscribe(Rc::new(move |status| sink.borrow_mut().push(status)));

        runtime.flush();
        runtime.flush();
        runtime.playing_now(TrackMetadata {
            artist_name: "Artist".to_string(),
            track_name: "Track".to_string(),
            release_name: None,
            duration_ms: 60_000,
        });

        let error = ConnectionStatus::Error {
            pending: 3,
            submitted: 5,
            set_aside: 1,
        };
        assert_eq!(runtime.status(), error);
        let published = published.borrow();
        // The replayed current status, then exactly one Error.
        assert_eq!(published.len(), 2);
        assert_eq!(published[1], error);
        assert!(runtime.command.borrow().is_none());
    }
}
