use crate::{FillCheckStage, FillRefusal};

/// A fill observation that cannot carry page content, identifiers, or error messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillDiagnostic {
    /// The adapter acknowledged executing the fill.
    Acknowledged,
    /// A measurement or grant check refused the fill.
    Refused {
        stage: FillCheckStage,
        reason: FillRefusal,
    },
}

impl FillDiagnostic {
    /// A complete JSON Lines record, including its terminating newline.
    #[must_use]
    pub fn json_line(self) -> &'static str {
        match self {
            Self::Acknowledged => "{\"schema\":1,\"event\":\"fill_acknowledged\"}\n",
            Self::Refused { .. } => "{\"schema\":1,\"event\":\"fill_refused\"}\n",
        }
    }

    /// A self-contained SVG status image rendered from the event alone.
    #[must_use]
    pub fn snapshot_svg(self) -> &'static str {
        match self {
            Self::Acknowledged => include_str!("diagnostic_images/acknowledged.svg"),
            Self::Refused { .. } => include_str!("diagnostic_images/refused.svg"),
        }
    }

    /// PNG of the same fixed status image. Contains no pixels from the application.
    #[must_use]
    pub fn snapshot_png(self) -> &'static [u8] {
        match self {
            Self::Acknowledged => include_bytes!("diagnostic_images/acknowledged.png"),
            Self::Refused { .. } => include_bytes!("diagnostic_images/refused.png"),
        }
    }
}
