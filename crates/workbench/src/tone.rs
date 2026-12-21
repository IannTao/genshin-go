//! Semantic status tones shared by native services and TSX bridge projections.

/// Semantic tone carried by player-facing notices and badges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    /// Neutral informational state.
    Neutral,
    /// Successful or primary accent state.
    Accent,
    /// Non-blocking warning state.
    Warning,
    /// Failure or destructive state.
    Danger,
}

/// Maps a semantic tone to its stable TSX tone key.
pub(crate) const fn tone_key(tone: Tone) -> &'static str {
    match tone {
        Tone::Neutral => "neutral",
        Tone::Accent => "accent",
        Tone::Warning => "warning",
        Tone::Danger => "danger",
    }
}
