//! In-memory transport adapter for multi-step protocol orchestration tests.

use serde_json::Value;
use std::collections::VecDeque;
use std::sync::Mutex;

use super::{Failure, Method, Request, Transport};

/// One request recorded by [`MemoryTransport`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Recorded {
    /// Contains the HTTP method of the recorded request.
    pub(crate) method: Method,
    /// Contains the endpoint URL of the recorded request.
    pub(crate) url: String,
    /// Contains the protocol headers sent with the recorded request.
    pub(crate) headers: Vec<(String, String)>,
    /// Contains the request body when one was sent.
    pub(crate) body: Option<String>,
    /// Contains the sensitive Cookie header value when one was attached.
    pub(crate) cookie: Option<String>,
}

/// Serves scripted JSON replies from memory and records each request in order.
pub(crate) struct MemoryTransport {
    replies: Mutex<VecDeque<Result<Value, Failure>>>,
    requests: Mutex<Vec<Recorded>>,
}

impl MemoryTransport {
    /// Builds a transport that returns `replies` in order.
    pub(crate) fn new(replies: Vec<Result<Value, Failure>>) -> Self {
        Self {
            replies: Mutex::new(replies.into()),
            requests: Mutex::new(Vec::new()),
        }
    }

    /// Returns the requests recorded so far, in send order.
    pub(crate) fn requests(&self) -> Vec<Recorded> {
        match self.requests.lock() {
            Ok(requests) => requests.clone(),
            Err(_) => Vec::new(),
        }
    }
}

#[async_trait::async_trait]
impl Transport for MemoryTransport {
    async fn send(&self, request: Request<'_>) -> Result<Value, Failure> {
        if let Ok(mut requests) = self.requests.lock() {
            requests.push(Recorded {
                method: request.method,
                url: request.url.to_owned(),
                headers: request
                    .headers
                    .iter()
                    .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                    .collect(),
                body: request.body.map(str::to_owned),
                cookie: request.cookie.map(str::to_owned),
            });
        }
        match self.replies.lock() {
            Ok(mut replies) => replies.pop_front().unwrap_or(Err(Failure::Network)),
            Err(_) => Err(Failure::Network),
        }
    }
}
