//! Shared sign-in values and the UI-free automatic sign-in scheduler.
//!
//! Community sign-in and game sign-in each keep their own persistence, switches,
//! and risk-control policy. This module owns the common lifecycle: the one-second
//! tick, Beijing day rollover, system-resume detection, immediate startup check,
//! timeout retry backoff, and generation checks that drop stale write-backs.

pub use genshin_go_core::sign_in::{
    AuthGuard, Clock, Completion, Failure, FailureDetail, Operation,
};

pub(crate) mod scheduler;
