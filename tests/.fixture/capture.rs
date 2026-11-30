//! Replays the recorded built-in capture login without starting a real helper.

use nsh_app_genshin_go::launcher::{CaptureLaunch, CaptureSession, CapturedFrame};
use nsh_core::prelude::*;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    time::Duration,
};

const FULL_LOGIN: &str = include_str!("../../src/capture/testdata/recorded_inventory.json");

/// Controls the recorded capture source and counts its lifecycle requests.
pub(super) struct Capture {
    pub(super) mode: Signal<u32>,
    pub(super) gate: Signal<u32>,
    pub(super) starts: Signal<u32>,
    pub(super) closes: Signal<u32>,
}

impl Capture {
    pub(super) fn new() -> Self {
        Self {
            mode: signal(0),
            gate: signal(0),
            starts: signal(0),
            closes: signal(0),
        }
    }

    pub(super) fn launch(&self) -> CaptureLaunch {
        self.starts.update(|count| *count += 1);
        let mode = self.mode;
        let gate = self.gate;
        let closes = self.closes;
        Box::pin(async move {
            while mode.get_untracked() == 1 {
                nsh_core::element::timer(Duration::from_millis(40)).await;
            }
            match mode.get_untracked() {
                2 => Err("已取消内置抓包管理员权限请求".into()),
                3 => Ok(quiet_session(closes)),
                4 => Ok(undecrypted_session(closes)),
                _ => Ok(session(gate, closes)),
            }
        })
    }
}

/// Keeps listening without delivering frames, like a game that never starts.
fn quiet_session(closes: Signal<u32>) -> CaptureSession {
    CaptureSession::new(
        || Box::pin(std::future::pending::<Result<Option<CapturedFrame>, String>>()),
        move || closes.update(|count| *count += 1),
    )
}

/// Delivers one frame outside the game ports, so traffic is seen but nothing decrypts.
fn undecrypted_session(closes: Signal<u32>) -> CaptureSession {
    let delivered = Rc::new(Cell::new(false));
    CaptureSession::new(
        move || {
            let delivered = delivered.clone();
            Box::pin(async move {
                if delivered.replace(true) {
                    return std::future::pending::<Result<Option<CapturedFrame>, String>>().await;
                }
                Ok(Some(CapturedFrame::new(vec![0; 42])))
            })
        },
        move || closes.update(|count| *count += 1),
    )
}

fn session(gate: Signal<u32>, closes: Signal<u32>) -> CaptureSession {
    let document: serde_json::Value =
        serde_json::from_str(FULL_LOGIN).expect("recorded capture fixture must stay valid");
    let frames: VecDeque<Vec<u8>> = document["frames"]
        .as_array()
        .expect("recorded capture fixture has frames")
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(decode_base64)
        .collect();
    let frames = Rc::new(RefCell::new(frames));
    let index = Rc::new(Cell::new(0_usize));
    CaptureSession::new(
        move || {
            let frames = frames.clone();
            let index = index.clone();
            Box::pin(async move {
                loop {
                    let position = index.get();
                    let pause = gate.get_untracked();
                    if pause != 0 && position == pause as usize {
                        nsh_core::element::timer(Duration::from_millis(40)).await;
                        continue;
                    }
                    let frame = frames.borrow_mut().pop_front();
                    index.set(position + 1);
                    return Ok(frame.map(CapturedFrame::new));
                }
            })
        },
        move || closes.update(|count| *count += 1),
    )
}

/// Decodes the fixture's standard padded Base64 without an extra dependency.
fn decode_base64(input: &str) -> Vec<u8> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut lookup = [u8::MAX; 256];
    for (index, &byte) in ALPHABET.iter().enumerate() {
        lookup[usize::from(byte)] = index as u8;
    }
    let mut decoded = Vec::with_capacity(input.len() * 3 / 4);
    let mut buffer = 0_u32;
    let mut bits = 0_u32;
    for byte in input.bytes() {
        if byte == b'=' {
            break;
        }
        let value = lookup[usize::from(byte)];
        if value == u8::MAX {
            continue;
        }
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            decoded.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    decoded
}

pub(super) fn controls(capture: Rc<Capture>, game_running: Signal<bool>) -> View {
    let starts = capture.starts;
    let closes = capture.closes;
    let full = capture.clone();
    let paused = capture.clone();
    let resume = capture.clone();
    let pending = capture.clone();
    let quiet = capture.clone();
    let undecrypted = capture.clone();
    let denied = capture;
    view()
        .flex_row()
        .flex_wrap()
        .gap_2()
        .child(
            view()
                .on_press(move || {
                    full.mode.set(0);
                    full.gate.set(0);
                })
                .child(text("模拟内置抓包完整登录")),
        )
        .child(
            view()
                .on_press(move || {
                    paused.mode.set(0);
                    paused.gate.set(5);
                })
                .child(text("模拟内置抓包在角色前暂停")),
        )
        .child(
            view()
                .on_press(move || resume.gate.set(0))
                .child(text("模拟内置抓包继续")),
        )
        .child(
            view()
                .on_press(move || pending.mode.set(1))
                .child(text("模拟内置抓包等待提权")),
        )
        .child(
            view()
                .on_press(move || quiet.mode.set(3))
                .child(text("模拟内置抓包无流量")),
        )
        .child(
            view()
                .on_press(move || undecrypted.mode.set(4))
                .child(text("模拟内置抓包未解密")),
        )
        .child(
            view()
                .on_press(move || denied.mode.set(2))
                .child(text("模拟内置抓包取消提权")),
        )
        .child(
            view()
                .on_press(move || game_running.set(false))
                .child(text("模拟游戏进程退出")),
        )
        .child(text(move || format!("内置抓包启动请求：{}", starts.get())))
        .child(text(move || format!("内置抓包关闭请求：{}", closes.get())))
}
