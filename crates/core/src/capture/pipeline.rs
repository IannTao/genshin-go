//! Decrypts captured game traffic, recognizes data packets by structure, and
//! exports the aggregated result as GOOD v3 data.
//!
//! Recognition never uses command IDs or outer protobuf field numbers: the
//! repeated entry field is chosen from the shape of each decrypted command,
//! then items, formal characters, and achievements are validated by their own
//! structural thresholds. Items merge by GUID so later batches cannot discard
//! earlier ones, and a new login session clears the previous aggregation.

pub mod export;
mod matcher;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use auto_artifactarium::{
    ConnectionPacket, GamePacket, GameSniffer,
    r#gen::protos::{AvatarInfo, Item},
};

use super::{
    game_data::GameData,
    login::{LoginError, LoginResponse, header_uid, parse_login_response},
    login_keys::DispatchKeys,
};

pub use export::Export;

/// How the latest recognized achievement batch affects existing marks.
#[derive(Clone, Copy, Debug, Default)]
pub struct AchievementCapture {
    /// Whether the latest batch was a complete list that may revoke marks.
    pub complete: bool,
    /// Identifies one complete list scan. Repeated saves of the same scan must
    /// not overwrite manual edits made after it was received.
    pub scan: u64,
}

/// Categories already observed in the current login session.
///
/// A category counts as received even when its complete list is empty, so
/// callers can distinguish "not yet arrived" from "arrived with no entries".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Received {
    pub items: bool,
    pub characters: bool,
    pub achievements: bool,
}

/// Incremental capture pipeline for one launcher process.
///
/// Unlike [`super::login::LoginDecoder`], which stops at the first verified
/// login, the pipeline keeps its sniffer alive and continues decoding the data
/// commands that follow the handshake.
pub struct Pipeline {
    data: GameData,
    sniffer: GameSniffer,
    uid: Option<u32>,
    received: Received,
    generation: u64,
    frames: u64,
    decrypted: u64,
    handshake_events: u64,
    items: BTreeMap<u64, Item>,
    characters: BTreeMap<u64, AvatarInfo>,
    achievements: BTreeSet<u32>,
    achievement_capture: AchievementCapture,
    player_props: matcher::PlayerProperties,
}

impl Pipeline {
    /// Creates a pipeline from loaded game data and the login dispatch keys.
    pub fn new(data: GameData, keys: &DispatchKeys) -> Self {
        Self {
            data,
            sniffer: GameSniffer::new().set_initial_keys(keys.keys().clone()),
            uid: None,
            received: Received::default(),
            generation: 0,
            frames: 0,
            decrypted: 0,
            handshake_events: 0,
            items: BTreeMap::new(),
            characters: BTreeMap::new(),
            achievements: BTreeSet::new(),
            achievement_capture: AchievementCapture::default(),
            player_props: matcher::PlayerProperties::default(),
        }
    }

    /// Feeds one captured Ethernet frame.
    ///
    /// Returns the verified login response when this frame carried a new
    /// session boundary. Handshake and disconnect frames reset aggregation so
    /// data from an earlier login can never leak into the next session.
    pub fn receive_frame(&mut self, frame: Vec<u8>) -> Result<Option<LoginResponse>, LoginError> {
        self.frames = self.frames.wrapping_add(1);
        let Some(packet) = self.sniffer.receive_packet(frame) else {
            return Ok(None);
        };
        match packet {
            GamePacket::Connection(ConnectionPacket::HandshakeRequested) => {
                self.handshake_events = self.handshake_events.wrapping_add(1);
                self.begin_session();
                Ok(None)
            }
            GamePacket::Connection(ConnectionPacket::Disconnected) => {
                self.begin_session();
                Ok(None)
            }
            GamePacket::Connection(ConnectionPacket::HandshakeEstablished) => {
                self.handshake_events = self.handshake_events.wrapping_add(1);
                Ok(None)
            }
            GamePacket::Connection(_) => Ok(None),
            GamePacket::Commands(commands) => {
                self.decrypted = self.decrypted.wrapping_add(commands.len() as u64);
                let mut login = None;
                for command in commands {
                    self.observe_header(&command.proto_header);
                    match parse_login_response(&self.sniffer, &command.proto_data) {
                        Ok(response) => {
                            if self.uid != Some(response.uid()) {
                                self.begin_session();
                            }
                            self.uid = Some(response.uid());
                            login = Some(response);
                        }
                        Err(LoginError::NotLoginResponse) => self.process(&command.proto_data),
                        // The command header already named the player; a token
                        // response that cannot be checked (channel builds or
                        // moved fields) must not abort the whole sync.
                        Err(error) if self.uid.is_some() => {
                            log::warn!("忽略无法校验的登录响应（已从命令头识别 UID）：{error}");
                            self.process(&command.proto_data);
                        }
                        Err(error) => return Err(error),
                    }
                }
                Ok(login)
            }
        }
    }

    /// Returns the verified game UID for the current login session.
    #[must_use]
    pub fn uid(&self) -> Option<u32> {
        self.uid
    }

    /// Returns which categories have arrived in the current login session.
    #[must_use]
    pub const fn received(&self) -> Received {
        self.received
    }

    /// Counts recognized data batches since this pipeline was created.
    ///
    /// Callers use this to avoid rebuilding a full export for frames that did
    /// not carry any recognized data. The counter never resets, so a new login
    /// session still looks like a change even when its first batch has the same
    /// index as the previous session's last save.
    #[must_use]
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Counts every captured frame fed into this pipeline, including frames
    /// outside the game ports.
    #[must_use]
    pub const fn frames(&self) -> u64 {
        self.frames
    }

    /// Counts decoded game commands, including commands with no recognized data.
    #[must_use]
    pub const fn decrypted(&self) -> u64 {
        self.decrypted
    }

    /// Counts observed login handshake requests and establishments.
    #[must_use]
    pub const fn handshake_events(&self) -> u64 {
        self.handshake_events
    }

    /// Builds a GOOD v3 export from everything received in this session.
    #[must_use]
    pub fn export(&self) -> Export {
        Export::build(
            self.uid,
            &self.items,
            &self.characters,
            &self.achievements,
            &self.achievement_capture,
            self.player_props.primogem,
            &self.data,
        )
    }

    /// Adopts the player UID carried by an unscrambled command header.
    ///
    /// The header is the most version-stable UID source: it survives token
    /// response field changes and is present on the data notifications even
    /// when the login response itself was dropped. A different UID starts a
    /// new session so two accounts can never mix in one aggregation.
    fn observe_header(&mut self, header: &[u8]) {
        let Some(uid) = header_uid(header) else {
            return;
        };
        if self.uid.is_some_and(|current| current != uid) {
            self.begin_session();
        }
        if self.uid != Some(uid) {
            log::info!("内置抓包从命令头识别游戏 UID {uid}");
        }
        self.uid = Some(uid);
    }

    fn begin_session(&mut self) {
        self.uid = None;
        self.received = Received::default();
        self.items.clear();
        self.characters.clear();
        self.achievements.clear();
        self.player_props = matcher::PlayerProperties::default();
        // Keep the scan counter monotonic across reconnects: a complete list in
        // the next session must still look newer than the last applied scan.
        self.achievement_capture.complete = false;
    }

    fn process(&mut self, data: &[u8]) {
        match matcher::classify(data) {
            Some(matcher::Batch::Items(items)) => {
                self.generation = self.generation.wrapping_add(1);
                self.received.items = true;
                for item in items {
                    self.items.insert(item.guid, item);
                }
            }
            Some(matcher::Batch::Characters(characters)) => {
                self.generation = self.generation.wrapping_add(1);
                self.received.characters = true;
                for character in characters {
                    self.characters.insert(character.guid, character);
                }
            }
            Some(matcher::Batch::PlayerProps(props)) => {
                self.generation = self.generation.wrapping_add(1);
                self.player_props = props;
            }
            Some(matcher::Batch::Achievements(batch)) => {
                self.generation = self.generation.wrapping_add(1);
                self.received.achievements = true;
                if batch.complete {
                    self.achievements = batch.completed.into_iter().collect();
                    self.achievement_capture.complete = true;
                    // Each complete notification is a new scan, even when its
                    // content matches the previous one: a second scan must
                    // correct manual edits made since the first.
                    self.achievement_capture.scan = self.achievement_capture.scan.wrapping_add(1);
                } else {
                    // A later partial update must not revoke marks the previous
                    // complete list left alone.
                    self.achievements.extend(batch.completed);
                    self.achievement_capture.complete = false;
                }
            }
            None => {}
        }
    }
}
