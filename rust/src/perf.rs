//! Field profiling counters for the bridge.
//!
//! The bridge's user-facing [`crate::Stats`] answer "how much"; these answer
//! "how well": how often TCP had to retransmit on the Wi-Fi leg, what woke the
//! loop and how long each pass took, and where packets were dropped. They are
//! cumulative since the bridge last started, exported as the `perf` object of
//! [`crate::native::snapshot_json`], and logged periodically by the Android
//! service so they can be read with `adb logcat -s CellBridgePerf`.
//!
//! Every counter is a relaxed atomic: they are diagnostics, read by another
//! thread at leisure, and need no ordering with the data path. Readers diff two
//! snapshots to get rates; nothing is reset on read, so several readers (the
//! service logger, the Flutter UI) cannot disturb each other.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

macro_rules! counters {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        /// The process-wide profiling counters.
        #[derive(Default)]
        pub(crate) struct Perf {
            $($(#[$doc])* pub(crate) $name: AtomicU64,)*
        }

        impl Perf {
            /// Zero every counter (the bridge is starting afresh).
            pub(crate) fn reset(&self) {
                $(self.$name.store(0, Ordering::Relaxed);)*
            }

            /// Every counter by name, for the JSON snapshot.
            pub(crate) fn to_json(&self) -> serde_json::Value {
                let mut map = serde_json::Map::new();
                $(map.insert(
                    stringify!($name).to_string(),
                    self.$name.load(Ordering::Relaxed).into(),
                );)*
                serde_json::Value::Object(map)
            }
        }
    };
}

counters! {
    // WireGuard socket.
    wg_rx_datagrams,
    wg_rx_bytes,
    wg_tx_datagrams,
    wg_tx_bytes,
    wg_send_errors,
    wg_decrypt_errors,
    /// A wake-up drained `TUNNEL_RECV_BATCH` datagrams and left more queued:
    /// the loop is falling behind the Wi-Fi link.
    wg_batch_full,
    /// Socket buffer sizes the kernel actually granted, in bytes.
    wg_rcvbuf,
    wg_sndbuf,

    // What woke the bridge loop.
    wake_tunnel,
    wake_udp_reply,
    wake_tick,
    wake_engine,
    wake_timer,

    // How long one loop pass (wake-up to end of servicing) took.
    loop_us_total,
    loop_under_1ms,
    loop_1_to_5ms,
    loop_5_to_20ms,
    loop_20_to_100ms,
    loop_over_100ms,
    loop_max_us,

    // TCP on the Wi-Fi leg, seen from the packets themselves.
    /// Segments smoltcp sent to LAN clients carrying data or SYN/FIN.
    tcp_out_segments,
    /// Of those, segments resending sequence space already sent: smoltcp's
    /// loss recovery (timeouts and fast retransmits).
    tcp_out_retransmits,
    tcp_out_retransmit_bytes,
    /// Segments from LAN clients carrying data or SYN/FIN.
    tcp_in_segments,
    /// Of those, retransmissions by the client: a packet or its ACK was lost.
    tcp_in_retransmits,
    tcp_out_resets,

    // TCP on the cellular leg.
    dial_ok,
    dial_failed,
    dial_ms_total,
    dial_ms_max,

    // UDP forwarding.
    udp_out_packets,
    udp_in_packets,
    udp_reply_dropped_oversize,
    udp_flows_opened,
    udp_open_failed,
    udp_flows_evicted,
}

/// The counters of the running bridge.
pub(crate) fn perf() -> &'static Perf {
    static PERF: std::sync::OnceLock<Perf> = std::sync::OnceLock::new();
    PERF.get_or_init(Perf::default)
}

/// Add `n` to a counter.
pub(crate) fn add(counter: &AtomicU64, n: u64) {
    counter.fetch_add(n, Ordering::Relaxed);
}

/// Raise a high-water-mark counter to at least `value`.
pub(crate) fn max(counter: &AtomicU64, value: u64) {
    counter.fetch_max(value, Ordering::Relaxed);
}

/// Record one loop pass of `elapsed`.
pub(crate) fn record_loop(elapsed: Duration) {
    let p = perf();
    let us = elapsed.as_micros().min(u128::from(u64::MAX)) as u64;
    add(&p.loop_us_total, us);
    max(&p.loop_max_us, us);
    let bucket = match us {
        0..1_000 => &p.loop_under_1ms,
        1_000..5_000 => &p.loop_1_to_5ms,
        5_000..20_000 => &p.loop_5_to_20ms,
        20_000..100_000 => &p.loop_20_to_100ms,
        _ => &p.loop_over_100ms,
    };
    add(bucket, 1);
}

/// Record a finished cellular dial.
pub(crate) fn record_dial(ok: bool, elapsed: Duration) {
    let p = perf();
    if ok {
        let ms = elapsed.as_millis().min(u128::from(u64::MAX)) as u64;
        add(&p.dial_ok, 1);
        add(&p.dial_ms_total, ms);
        max(&p.dial_ms_max, ms);
    } else {
        add(&p.dial_failed, 1);
    }
}

/// How long an idle connection's sequence state is kept.
const SEQ_IDLE: Duration = Duration::from_secs(120);

/// Bound on tracked connection directions; past it the table starts over.
const SEQ_MAX_ENTRIES: usize = 8192;

/// Which way a TCP segment is travelling on the Wi-Fi leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// From smoltcp to a LAN client.
    Out,
    /// From a LAN client to smoltcp.
    In,
}

/// What [`SeqTracker::observe`] made of one packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Segment {
    /// Not TCP, or a bare ACK / window update with no sequence space.
    Ignored,
    /// New sequence space.
    Fresh,
    /// Some or all of it was sent before; `bytes` of payload.
    Retransmit { bytes: u64 },
}

/// Detects TCP retransmissions by remembering how far each connection
/// direction's sequence numbers have reached.
///
/// smoltcp keeps its retransmit events to itself, so they are recovered from
/// the wire: a segment whose sequence range ends at or below the highest one
/// already seen for that direction is a resend. Window probes and keepalives
/// count too, but they are rare next to real loss recovery.
#[derive(Default)]
pub(crate) struct SeqTracker {
    /// (source ip, source port, destination ip, destination port) to the next
    /// expected sequence number and when it was last seen.
    next: HashMap<(u32, u16, u32, u16), (u32, Instant)>,
}

impl SeqTracker {
    /// Classify one IPv4 packet and count it in [`perf`].
    pub(crate) fn observe(&mut self, packet: &[u8], direction: Direction, now: Instant) -> Segment {
        let segment = self.classify(packet, now);
        let p = perf();
        let (segments, retransmits) = match direction {
            Direction::Out => (&p.tcp_out_segments, &p.tcp_out_retransmits),
            Direction::In => (&p.tcp_in_segments, &p.tcp_in_retransmits),
        };
        match segment {
            Segment::Ignored => {}
            Segment::Fresh => add(segments, 1),
            Segment::Retransmit { bytes } => {
                add(segments, 1);
                add(retransmits, 1);
                if direction == Direction::Out {
                    add(&p.tcp_out_retransmit_bytes, bytes);
                }
            }
        }
        if direction == Direction::Out && is_tcp_reset(packet) {
            add(&p.tcp_out_resets, 1);
        }
        segment
    }

    fn classify(&mut self, packet: &[u8], now: Instant) -> Segment {
        let Some(tcp) = parse_tcp(packet) else {
            return Segment::Ignored;
        };
        let span = tcp.payload_len + u32::from(tcp.syn) + u32::from(tcp.fin);
        if span == 0 {
            return Segment::Ignored;
        }
        let end = tcp.seq.wrapping_add(span);

        if tcp.syn {
            // A SYN starts the direction afresh (a reused four-tuple included).
            let previous = self.next.insert(tcp.key, (end, now));
            return match previous {
                Some((next, _)) if next == end => Segment::Retransmit { bytes: 0 },
                _ => Segment::Fresh,
            };
        }

        if self.next.len() >= SEQ_MAX_ENTRIES && !self.next.contains_key(&tcp.key) {
            self.next.clear();
        }
        let entry = self.next.entry(tcp.key).or_insert((tcp.seq, now));
        entry.1 = now;
        // `end <= next`, in sequence-space (wrapping) order: nothing new.
        let behind = |a: u32, b: u32| (b.wrapping_sub(a) as i32) >= 0;
        if behind(end, entry.0) {
            Segment::Retransmit {
                bytes: u64::from(tcp.payload_len),
            }
        } else if !behind(entry.0, tcp.seq) {
            // Starts before `next` but runs past it: partly a resend.
            let resent = entry.0.wrapping_sub(tcp.seq).min(tcp.payload_len);
            entry.0 = end;
            Segment::Retransmit {
                bytes: u64::from(resent),
            }
        } else {
            entry.0 = end;
            Segment::Fresh
        }
    }

    /// Forget connection directions idle for longer than [`SEQ_IDLE`].
    pub(crate) fn expire(&mut self, now: Instant) {
        self.next
            .retain(|_, (_, seen)| now.saturating_duration_since(*seen) < SEQ_IDLE);
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.next.len()
    }
}

/// The fields of an IPv4/TCP packet the tracker needs.
struct TcpView {
    key: (u32, u16, u32, u16),
    seq: u32,
    payload_len: u32,
    syn: bool,
    fin: bool,
}

fn parse_tcp(packet: &[u8]) -> Option<TcpView> {
    if packet.len() < 20 || packet[0] >> 4 != 4 || packet[9] != 6 {
        return None;
    }
    let ihl = usize::from(packet[0] & 0x0f) * 4;
    let total = usize::from(u16::from_be_bytes([packet[2], packet[3]])).min(packet.len());
    if ihl < 20 || total < ihl + 20 {
        return None;
    }
    let tcp = &packet[ihl..total];
    let doff = usize::from(tcp[12] >> 4) * 4;
    if doff < 20 || doff > tcp.len() {
        return None;
    }
    let ip = |at: usize| u32::from_be_bytes([packet[at], packet[at + 1], packet[at + 2], packet[at + 3]]);
    let port = |at: usize| u16::from_be_bytes([tcp[at], tcp[at + 1]]);
    Some(TcpView {
        key: (ip(12), port(0), ip(16), port(2)),
        seq: u32::from_be_bytes([tcp[4], tcp[5], tcp[6], tcp[7]]),
        payload_len: (tcp.len() - doff) as u32,
        syn: tcp[13] & 0x02 != 0,
        fin: tcp[13] & 0x01 != 0,
    })
}

fn is_tcp_reset(packet: &[u8]) -> bool {
    if packet.len() < 20 || packet[0] >> 4 != 4 || packet[9] != 6 {
        return false;
    }
    let ihl = usize::from(packet[0] & 0x0f) * 4;
    packet.len() > ihl + 13 && packet[ihl + 13] & 0x04 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYN: u8 = 0x02;
    const ACK: u8 = 0x10;
    const RST: u8 = 0x04;

    /// A minimal IPv4/TCP packet (checksums are irrelevant to the tracker).
    fn tcp(src_port: u16, seq: u32, flags: u8, payload: usize) -> Vec<u8> {
        let total = 40 + payload;
        let mut p = vec![0u8; total];
        p[0] = 0x45;
        p[2..4].copy_from_slice(&(total as u16).to_be_bytes());
        p[9] = 6;
        p[12..16].copy_from_slice(&[1, 1, 1, 1]);
        p[16..20].copy_from_slice(&[10, 0, 0, 1]);
        p[20..22].copy_from_slice(&src_port.to_be_bytes());
        p[22..24].copy_from_slice(&443u16.to_be_bytes());
        p[24..28].copy_from_slice(&seq.to_be_bytes());
        p[32] = 5 << 4;
        p[33] = flags;
        p
    }

    #[test]
    fn new_data_is_fresh_and_a_resend_is_a_retransmit() {
        let mut t = SeqTracker::default();
        let now = Instant::now();
        assert_eq!(t.classify(&tcp(1, 100, SYN, 0), now), Segment::Fresh);
        assert_eq!(t.classify(&tcp(1, 101, ACK, 1000), now), Segment::Fresh);
        assert_eq!(t.classify(&tcp(1, 1101, ACK, 1000), now), Segment::Fresh);
        assert_eq!(
            t.classify(&tcp(1, 101, ACK, 1000), now),
            Segment::Retransmit { bytes: 1000 },
            "the first segment sent again"
        );
        assert_eq!(
            t.classify(&tcp(1, 1601, ACK, 1000), now),
            Segment::Retransmit { bytes: 500 },
            "half resent, half new"
        );
        assert_eq!(t.classify(&tcp(1, 2601, ACK, 10), now), Segment::Fresh);
    }

    #[test]
    fn bare_acks_are_ignored_and_a_repeated_syn_is_a_retransmit() {
        let mut t = SeqTracker::default();
        let now = Instant::now();
        assert_eq!(t.classify(&tcp(2, 5, ACK, 0), now), Segment::Ignored);
        assert_eq!(t.classify(&tcp(2, 5, SYN, 0), now), Segment::Fresh);
        assert_eq!(
            t.classify(&tcp(2, 5, SYN, 0), now),
            Segment::Retransmit { bytes: 0 }
        );
    }

    #[test]
    fn sequence_wraparound_is_not_mistaken_for_a_resend() {
        let mut t = SeqTracker::default();
        let now = Instant::now();
        t.classify(&tcp(3, u32::MAX - 500, SYN, 0), now);
        assert_eq!(t.classify(&tcp(3, u32::MAX - 499, ACK, 1000), now), Segment::Fresh);
        assert_eq!(t.classify(&tcp(3, 500, ACK, 1000), now), Segment::Fresh);
    }

    #[test]
    fn idle_directions_expire() {
        let mut t = SeqTracker::default();
        let start = Instant::now();
        t.classify(&tcp(4, 1, SYN, 0), start);
        t.expire(start + SEQ_IDLE);
        assert_eq!(t.len(), 0);
    }

    #[test]
    fn resets_are_recognised() {
        assert!(is_tcp_reset(&tcp(5, 1, RST, 0)));
        assert!(!is_tcp_reset(&tcp(5, 1, ACK, 0)));
    }

    #[test]
    fn loop_passes_land_in_their_bucket() {
        // Other tests share the global counters, so only check deltas.
        let p = perf();
        let before = p.loop_5_to_20ms.load(Ordering::Relaxed);
        record_loop(Duration::from_millis(7));
        assert!(p.loop_5_to_20ms.load(Ordering::Relaxed) > before);
        assert!(p.loop_max_us.load(Ordering::Relaxed) >= 7_000);
    }
}
