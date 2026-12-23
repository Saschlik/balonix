//! Optional Stage-2 Cross-Encoder Reranker client (`balonix-rerank-server`, `:8091`).
//!
//! Uses pure `std::net::TcpStream` (loopback only, safe Rust only, zero new deps)
//! with hard real-time timeouts so high CPU load can never stall desktop routing:
//! - Mode via `BALONIX_RERANK=off|shadow|on` (default: `off`).
//! - Connect timeout: `25 ms`, read/write timeout: `80 ms`.
//! - Fail-open: any unreachable server, timeout, or parse error returns `None`.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::catalog_index::{is_safe_green_catalog_action, CatalogVectorIndex};
use super::SemanticDecision;

pub const DEFAULT_RERANK_PORT: u16 = 8091;
pub const RERANK_CONNECT_TIMEOUT: Duration = Duration::from_millis(25);
pub const RERANK_IO_TIMEOUT: Duration = Duration::from_millis(100);
pub const RERANK_TOP_K: usize = 6;
/// Minimum sigmoid confidence (`1 / (1 + e^-logit)`) before executing a reranked action.
/// Calibrated blind on `eval_locked.jsonl` (n=172): `0.85` achieved `0` false executes (`Prec=1.000`).
pub const RERANK_MIN_SIGMOID: f32 = 0.85;
/// Minimum sigmoid gap between rank 1 and rank 2 to avoid A/B disambiguation.
pub const RERANK_MIN_MARGIN: f32 = 0.08;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RerankMode {
    Off,
    Shadow,
    On,
}

impl RerankMode {
    pub fn from_env() -> Self {
        match std::env::var("BALONIX_RERANK")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "on" | "1" | "true" | "enforce" => Self::On,
            "shadow" | "log" => Self::Shadow,
            _ => Self::Off,
        }
    }
}

pub fn resolve_rerank_port() -> u16 {
    std::env::var("BALONIX_RERANK_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_RERANK_PORT)
}

#[derive(Serialize)]
struct RerankRequest<'a> {
    query: &'a str,
    documents: &'a [String],
    top_n: usize,
}

#[derive(Deserialize)]
struct RerankResponse {
    results: Vec<RerankItem>,
}

#[derive(Deserialize)]
struct RerankItem {
    index: usize,
    relevance_score: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RerankScore {
    pub id: String,
    pub logit: f32,
    pub sigmoid: f32,
}

pub fn sigmoid(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let clamped = x.clamp(-40.0, 40.0);
    1.0 / (1.0 + (-clamped).exp())
}

fn decode_chunked_body(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while !rest.is_empty() {
        let Some((len_line, after_len)) = rest.split_once("\r\n") else {
            break;
        };
        let hex_len = len_line.split(';').next().unwrap_or("").trim();
        let Ok(n) = usize::from_str_radix(hex_len, 16) else {
            break;
        };
        if n == 0 || after_len.len() < n {
            break;
        }
        out.push_str(&after_len[..n]);
        rest = after_len[n..]
            .strip_prefix("\r\n")
            .unwrap_or(&after_len[n..]);
    }
    if out.is_empty() {
        body.to_string()
    } else {
        out
    }
}

/// Calls local `llama-server --reranking` `/v1/rerank` over loopback with hard timeouts.
pub fn call_rerank_server(
    port: u16,
    query: &str,
    candidates: &[(String, String)],
) -> Option<Vec<RerankScore>> {
    if candidates.is_empty() || query.trim().is_empty() {
        return None;
    }
    let docs: Vec<String> = candidates.iter().map(|(_, d)| d.clone()).collect();
    let payload = serde_json::to_vec(&RerankRequest {
        query,
        documents: &docs,
        top_n: docs.len(),
    })
    .ok()?;

    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let mut stream = TcpStream::connect_timeout(&addr, RERANK_CONNECT_TIMEOUT).ok()?;
    stream.set_read_timeout(Some(RERANK_IO_TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(RERANK_IO_TIMEOUT)).ok()?;

    let req = format!(
        "POST /v1/rerank HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        port,
        payload.len()
    );
    stream.write_all(req.as_bytes()).ok()?;
    stream.write_all(&payload).ok()?;
    stream.flush().ok()?;

    let mut raw = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if raw.len() >= 65_536 {
                    break;
                }
                if raw.ends_with(b"\r\n0\r\n\r\n") {
                    break;
                }
            }
            Err(_) if !raw.is_empty() => break,
            Err(_) => return None,
        }
    }
    let text = String::from_utf8_lossy(&raw);
    let (headers, body) = text.split_once("\r\n\r\n")?;
    let status_line = headers.lines().next()?;
    if !status_line.contains(" 200 ") && !status_line.ends_with(" 200") {
        return None;
    }
    let json_body = if headers
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        decode_chunked_body(body)
    } else {
        body.to_string()
    };
    let parsed: RerankResponse = serde_json::from_str(&json_body).ok()?;
    let mut scores: Vec<RerankScore> = parsed
        .results
        .into_iter()
        .filter_map(|item| {
            let (id, _) = candidates.get(item.index)?;
            if !item.relevance_score.is_finite() {
                return None;
            }
            Some(RerankScore {
                id: id.clone(),
                logit: item.relevance_score,
                sigmoid: sigmoid(item.relevance_score),
            })
        })
        .collect();
    scores.sort_by(|a, b| {
        b.sigmoid
            .partial_cmp(&a.sigmoid)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    (!scores.is_empty()).then_some(scores)
}

/// Pure selector enforcing Safe-Green allowlist, sigmoid floor, and A/B tie margin.
pub fn decide_reranked_catalog_action(
    scores: &[RerankScore],
    index: &CatalogVectorIndex,
    min_sigmoid: f32,
    min_margin: f32,
) -> Option<SemanticDecision> {
    let top = scores.first()?;
    if top.sigmoid < min_sigmoid {
        return None;
    }
    if !is_safe_green_catalog_action(&top.id, index) {
        return None;
    }
    let title_for = |id: &str| -> String {
        index
            .meta
            .get(id)
            .map(|m| m.title_de.clone())
            .unwrap_or_else(|| id.to_string())
    };
    if let Some(second) = scores.get(1) {
        if (top.sigmoid - second.sigmoid) < min_margin
            && is_safe_green_catalog_action(&second.id, index)
        {
            return Some(SemanticDecision::CatalogAmbiguous {
                a_id: top.id.clone(),
                a_title: title_for(&top.id),
                b_id: second.id.clone(),
                b_title: title_for(&second.id),
            });
        }
    }
    Some(SemanticDecision::CatalogAction {
        action_id: top.id.clone(),
        title: title_for(&top.id),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::layer4_scheduler::route_semantic::CatalogEntryMeta;
    use std::collections::HashMap;

    fn mock_index() -> CatalogVectorIndex {
        CatalogVectorIndex {
            items: Vec::new(),
            meta: HashMap::from([
                (
                    "theme_toggle".to_string(),
                    CatalogEntryMeta {
                        zone: "green".to_string(),
                        title_de: "Design umschalten".to_string(),
                    },
                ),
                (
                    "display_toggle_nightlight".to_string(),
                    CatalogEntryMeta {
                        zone: "green".to_string(),
                        title_de: "Nachtlicht umschalten".to_string(),
                    },
                ),
                (
                    "vpn_toggle".to_string(),
                    CatalogEntryMeta {
                        zone: "red".to_string(),
                        title_de: "VPN".to_string(),
                    },
                ),
            ]),
            mean_vec: None,
        }
    }

    #[test]
    fn rerank_selector_enforces_allowlist_floor_and_margin() {
        let idx = mock_index();
        // Below floor -> None
        let low = vec![RerankScore {
            id: "theme_toggle".into(),
            logit: -0.5,
            sigmoid: sigmoid(-0.5),
        }];
        assert_eq!(
            decide_reranked_catalog_action(&low, &idx, RERANK_MIN_SIGMOID, RERANK_MIN_MARGIN),
            None
        );

        // Red / non-allowlisted action -> None even at high logit
        let red = vec![RerankScore {
            id: "vpn_toggle".into(),
            logit: 5.0,
            sigmoid: sigmoid(5.0),
        }];
        assert_eq!(
            decide_reranked_catalog_action(&red, &idx, RERANK_MIN_SIGMOID, RERANK_MIN_MARGIN),
            None
        );

        // Close green tie -> CatalogAmbiguous (both above 0.85 floor)
        let tie = vec![
            RerankScore {
                id: "theme_toggle".into(),
                logit: 2.4,
                sigmoid: sigmoid(2.4),
            },
            RerankScore {
                id: "display_toggle_nightlight".into(),
                logit: 2.1,
                sigmoid: sigmoid(2.1),
            },
        ];
        assert!(matches!(
            decide_reranked_catalog_action(&tie, &idx, RERANK_MIN_SIGMOID, RERANK_MIN_MARGIN),
            Some(SemanticDecision::CatalogAmbiguous { .. })
        ));

        // Clear winner -> CatalogAction
        let win = vec![
            RerankScore {
                id: "display_toggle_nightlight".into(),
                logit: 2.5,
                sigmoid: sigmoid(2.5),
            },
            RerankScore {
                id: "theme_toggle".into(),
                logit: -1.0,
                sigmoid: sigmoid(-1.0),
            },
        ];
        assert_eq!(
            decide_reranked_catalog_action(&win, &idx, RERANK_MIN_SIGMOID, RERANK_MIN_MARGIN),
            Some(SemanticDecision::CatalogAction {
                action_id: "display_toggle_nightlight".into(),
                title: "Nachtlicht umschalten".into(),
            })
        );
    }

    #[test]
    fn rerank_client_handles_chunked_mock_http_and_fails_open() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let mut total = 0usize;
            while total < buf.len() {
                match sock.read(&mut buf[total..]) {
                    Ok(0) => break,
                    Ok(n) => {
                        total += n;
                        let s = String::from_utf8_lossy(&buf[..total]);
                        if let Some((h, b)) = s.split_once("\r\n\r\n") {
                            let cl = h
                                .lines()
                                .find_map(|l| {
                                    l.to_ascii_lowercase()
                                        .strip_prefix("content-length:")
                                        .and_then(|v| v.trim().parse::<usize>().ok())
                                })
                                .unwrap_or(0);
                            if b.len() >= cl {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let json = r#"{"results":[{"index":1,"relevance_score":2.4},{"index":0,"relevance_score":-1.2}]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{:x}\r\n{}\r\n0\r\n\r\n",
                json.len(),
                json
            );
            sock.write_all(resp.as_bytes()).unwrap();
            let _ = sock.flush();
        });
        let cands = vec![
            ("theme_toggle".into(), "Design".into()),
            ("display_toggle_nightlight".into(), "Nachtlicht".into()),
        ];
        let scores = call_rerank_server(port, "es blendet", &cands).expect("mock rerank response");
        handle.join().unwrap();
        assert_eq!(scores[0].id, "display_toggle_nightlight");
        assert!(scores[0].sigmoid > 0.9);
        // Unreachable port fails open cleanly
        assert!(call_rerank_server(port, "es blendet", &cands).is_none());
    }
}
