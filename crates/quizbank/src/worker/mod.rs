pub mod processor;
pub mod queue;

pub use processor::{recovery_action_for_status, retry_process, DocumentStatus, RecoveryAction};
pub use queue::{ProcessingJob, ProcessingQueue, ProcessingType};

pub const MAX_PROCESS_ATTEMPTS: usize = 3;
