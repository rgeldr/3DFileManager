use crate::printers::snapshot::PrinterSnapshot;
use crate::printers::store::{PrinterConfig, PrinterKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrinterBackendKind {
    BambuLan,
    Moonraker,
}

impl From<PrinterKind> for PrinterBackendKind {
    fn from(value: PrinterKind) -> Self {
        match value {
            PrinterKind::BambuLan => Self::BambuLan,
            PrinterKind::Moonraker => Self::Moonraker,
        }
    }
}

/// Protocol adapters implement this trait. PR 1 defines the contract; Moonraker and Bambu land in later PRs.
pub trait PrinterBackend: Send {
    fn config(&self) -> &PrinterConfig;
    fn snapshot(&self) -> PrinterSnapshot;
    /// Reachability plus protocol-specific handshake when implemented.
    fn test_connection(&self, secret: Option<&str>) -> Result<String, String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printer_backend_kind_maps_from_printer_kind() {
        assert_eq!(
            PrinterBackendKind::from(PrinterKind::BambuLan),
            PrinterBackendKind::BambuLan
        );
        assert_eq!(
            PrinterBackendKind::from(PrinterKind::Moonraker),
            PrinterBackendKind::Moonraker
        );
    }
}