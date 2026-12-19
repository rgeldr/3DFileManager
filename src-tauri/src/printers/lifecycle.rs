use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PrinterLifecycleEventKind {
    JobStarted,
    JobFinished,
    JobFailed,
    JobCancelled,
}

/// Emitted when a printer job transitions. PR #77 will consume these via `PrintLifecycleSink`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterLifecycleEvent {
    pub printer_id: String,
    pub kind: PrinterLifecycleEventKind,
    pub job_name: String,
    pub matched_basename: Option<String>,
    pub observed_at: i64,
}

pub trait PrintLifecycleSink: Send + Sync {
    fn on_printer_lifecycle(&self, event: PrinterLifecycleEvent);
}

#[derive(Debug, Default)]
pub struct NoopPrintLifecycleSink;

impl PrintLifecycleSink for NoopPrintLifecycleSink {
    fn on_printer_lifecycle(&self, _event: PrinterLifecycleEvent) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    struct RecordingSink(Arc<Mutex<Vec<PrinterLifecycleEvent>>>);

    impl PrintLifecycleSink for RecordingSink {
        fn on_printer_lifecycle(&self, event: PrinterLifecycleEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    #[test]
    fn noop_sink_does_not_panic() {
        NoopPrintLifecycleSink.on_printer_lifecycle(PrinterLifecycleEvent {
            printer_id: "p".into(),
            kind: PrinterLifecycleEventKind::JobStarted,
            job_name: "benchy.gcode".into(),
            matched_basename: Some("benchy.gcode".into()),
            observed_at: 1,
        });
    }

    #[test]
    fn recording_sink_receives_events() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink = RecordingSink(log.clone());
        sink.on_printer_lifecycle(PrinterLifecycleEvent {
            printer_id: "p".into(),
            kind: PrinterLifecycleEventKind::JobFinished,
            job_name: "part.gcode".into(),
            matched_basename: None,
            observed_at: 2,
        });
        assert_eq!(log.lock().unwrap().len(), 1);
    }
}