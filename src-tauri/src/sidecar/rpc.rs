//! JSON-RPC 2.0 client over a pair of byte streams, one JSON object per line.
//!
//! Generic over the streams so tests can drive it with in-memory pipes. Request
//! params are never logged: `keys.set` carries an API key.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

/// Why a sidecar call failed. Serialised as-is for the frontend.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SidecarError {
    /// The sidecar could not be started.
    NotStarted { message: String },
    /// Writing the request failed.
    Io { message: String },
    /// No reply within the time limit.
    Timeout,
    /// The sidecar exited or closed its stdout.
    Disconnected,
    /// The sidecar answered with a JSON-RPC error. `data.code` carries the
    /// adapter error code (`no_key`, `auth`, `rate_limit`, ...) when there is one.
    Rpc {
        code: i64,
        message: String,
        data: Option<Value>,
    },
}

impl std::fmt::Display for SidecarError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotStarted { message } => write!(f, "sidecar not started: {message}"),
            Self::Io { message } => write!(f, "sidecar I/O error: {message}"),
            Self::Timeout => write!(f, "sidecar did not answer in time"),
            Self::Disconnected => write!(f, "sidecar stopped"),
            Self::Rpc { code, message, .. } => write!(f, "sidecar error {code}: {message}"),
        }
    }
}

impl std::error::Error for SidecarError {}

type Reply = Result<Value, SidecarError>;
type Pending = Arc<Mutex<HashMap<u64, Sender<Reply>>>>;

pub struct RpcClient {
    writer: Mutex<Box<dyn Write + Send>>,
    pending: Pending,
    next_id: AtomicU64,
    alive: Arc<AtomicBool>,
}

impl RpcClient {
    /// Start reading replies from `reader` on a background thread.
    pub fn new<R, W>(reader: R, writer: W) -> Self
    where
        R: BufRead + Send + 'static,
        W: Write + Send + 'static,
    {
        let pending: Pending = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        let (p, a) = (pending.clone(), alive.clone());
        thread::Builder::new()
            .name("sidecar-reader".into())
            .spawn(move || read_replies(reader, p, a))
            .expect("spawn sidecar reader thread");
        Self {
            writer: Mutex::new(Box::new(writer)),
            pending,
            next_id: AtomicU64::new(1),
            alive,
        }
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Call `method` and wait up to `timeout` for the reply. Safe from many threads.
    pub fn call(&self, method: &str, params: Value, timeout: Duration) -> Reply {
        if !self.is_alive() {
            return Err(SidecarError::Disconnected);
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        lock(&self.pending).insert(id, tx);

        let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let mut line = serde_json::to_vec(&request).expect("JSON values always serialise");
        line.push(b'\n');
        let written = {
            let mut writer = lock(&self.writer);
            writer.write_all(&line).and_then(|()| writer.flush())
        };
        if let Err(err) = written {
            lock(&self.pending).remove(&id);
            return Err(SidecarError::Io {
                message: err.to_string(),
            });
        }

        match rx.recv_timeout(timeout) {
            Ok(reply) => reply,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                lock(&self.pending).remove(&id);
                Err(SidecarError::Timeout)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(SidecarError::Disconnected),
        }
    }
}

fn lock<T: ?Sized>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    // A panic elsewhere must not wedge every later call.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read_replies<R: BufRead>(reader: R, pending: Pending, alive: Arc<AtomicBool>) {
    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            eprintln!("[sidecar] ignored a reply that is not JSON");
            continue;
        };
        let Some(id) = message.get("id").and_then(Value::as_u64) else {
            // Replies with a null id are protocol errors about lines we could not send.
            eprintln!("[sidecar] ignored a reply without an id");
            continue;
        };
        let Some(tx) = lock(&pending).remove(&id) else {
            continue; // the caller already gave up (timeout)
        };
        let reply = match (message.get("result"), message.get("error")) {
            (Some(result), None) => Ok(result.clone()),
            (_, Some(error)) => Err(SidecarError::Rpc {
                code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
                message: error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown error")
                    .to_owned(),
                data: error.get("data").cloned(),
            }),
            (None, None) => Err(SidecarError::Rpc {
                code: -32603,
                message: "reply has neither result nor error".into(),
                data: None,
            }),
        };
        let _ = tx.send(reply);
    }
    alive.store(false, Ordering::SeqCst);
    for (_, tx) in lock(&pending).drain() {
        let _ = tx.send(Err(SidecarError::Disconnected));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, PipeReader, PipeWriter, pipe};

    /// A fake sidecar on a thread: reads requests, answers with `respond`.
    fn fake_sidecar(
        respond: impl Fn(&Value) -> Option<Value> + Send + 'static,
    ) -> (RpcClient, thread::JoinHandle<()>) {
        let (to_sidecar_r, to_sidecar_w): (PipeReader, PipeWriter) = pipe().unwrap();
        let (from_sidecar_r, mut from_sidecar_w) = pipe().unwrap();
        let handle = thread::spawn(move || {
            for line in BufReader::new(to_sidecar_r).lines() {
                let request: Value = serde_json::from_str(&line.unwrap()).unwrap();
                if let Some(reply) = respond(&request) {
                    writeln!(from_sidecar_w, "{reply}").unwrap();
                }
            }
        });
        let client = RpcClient::new(BufReader::new(from_sidecar_r), to_sidecar_w);
        (client, handle)
    }

    const T: Duration = Duration::from_secs(5);

    #[test]
    fn result_comes_back() {
        let (client, _h) = fake_sidecar(|req| {
            assert_eq!(req["jsonrpc"], "2.0");
            assert_eq!(req["method"], "system.ping");
            Some(json!({"jsonrpc": "2.0", "id": req["id"], "result": {"version": "0.1.0"}}))
        });
        let result = client.call("system.ping", json!({}), T).unwrap();
        assert_eq!(result, json!({"version": "0.1.0"}));
    }

    #[test]
    fn error_keeps_adapter_code() {
        let (client, _h) = fake_sidecar(|req| {
            Some(json!({"jsonrpc": "2.0", "id": req["id"], "error": {
                "code": -32000, "message": "no API key stored", "data": {"code": "no_key"}}}))
        });
        let err = client.call("models.ask", json!({}), T).unwrap_err();
        assert_eq!(
            err,
            SidecarError::Rpc {
                code: -32000,
                message: "no API key stored".into(),
                data: Some(json!({"code": "no_key"})),
            }
        );
    }

    #[test]
    fn concurrent_calls_match_by_id() {
        // Answer every other request late, so replies arrive out of order.
        let (client, _h) = fake_sidecar(|req| {
            let n = req["params"]["n"].as_u64().unwrap();
            if n % 2 == 0 {
                thread::sleep(Duration::from_millis(20));
            }
            Some(json!({"jsonrpc": "2.0", "id": req["id"], "result": n * 10}))
        });
        let client = Arc::new(client);
        let handles: Vec<_> = (0..8u64)
            .map(|n| {
                let c = client.clone();
                thread::spawn(move || c.call("echo", json!({"n": n}), T).unwrap())
            })
            .collect();
        let got: Vec<Value> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(got, (0..8u64).map(|n| json!(n * 10)).collect::<Vec<_>>());
    }

    #[test]
    fn timeout_when_no_reply() {
        let (client, _h) = fake_sidecar(|_| None);
        let err = client
            .call("models.ask", json!({}), Duration::from_millis(50))
            .unwrap_err();
        assert_eq!(err, SidecarError::Timeout);
    }

    #[test]
    fn exit_fails_pending_and_later_calls() {
        let (to_sidecar_r, to_sidecar_w) = pipe().unwrap();
        let (from_sidecar_r, from_sidecar_w) = pipe().unwrap();
        // The "sidecar" reads one request, then exits without replying.
        let h = thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(to_sidecar_r).read_line(&mut line).unwrap();
            drop(from_sidecar_w);
        });
        let client = RpcClient::new(BufReader::new(from_sidecar_r), to_sidecar_w);
        let err = client.call("models.ask", json!({}), T).unwrap_err();
        assert_eq!(err, SidecarError::Disconnected);
        h.join().unwrap();
        assert!(!client.is_alive());
        assert_eq!(
            client.call("system.ping", json!({}), T).unwrap_err(),
            SidecarError::Disconnected
        );
    }

    #[test]
    fn errors_serialise_for_the_frontend() {
        let v = serde_json::to_value(SidecarError::Timeout).unwrap();
        assert_eq!(v, json!({"kind": "timeout"}));
    }
}
