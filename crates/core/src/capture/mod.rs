//! Built-in packet capture: login key loading, login response decoding,
//! structure-based data matching, GOOD aggregation, and self-hosted game data
//! tables.

#[doc(hidden)]
pub mod game_data;
#[cfg(test)]
mod golden;
#[doc(hidden)]
pub mod login;
#[doc(hidden)]
pub mod login_keys;
#[cfg(test)]
mod oodle_tests;
#[doc(hidden)]
pub mod pcap;
#[doc(hidden)]
pub mod pipeline;
#[cfg(test)]
pub(super) mod test_wire;
#[cfg(test)]
mod wire_tests;
