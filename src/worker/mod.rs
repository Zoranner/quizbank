pub mod processor;
pub mod queue;

pub use processor::{
    recover_startup_queue, recovery_action_for_status, retry_process, spawn_worker, DocumentStatus,
    RecoveryAction, WorkerError, WorkerLimits,
};
pub use queue::{ProcessingJob, ProcessingQueue, ProcessingType};

pub const MAX_PROCESS_ATTEMPTS: usize = 3;
