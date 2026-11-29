//! Built-in packet capture: login key loading, login response decoding,
//! structure-based data matching, GOOD aggregation, and self-hosted game data
//! tables.

pub(crate) mod game_data;
pub(crate) mod login;
pub(crate) mod login_keys;
pub(crate) mod pipeline;
