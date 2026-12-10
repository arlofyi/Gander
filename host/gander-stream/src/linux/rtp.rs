// SPDX-License-Identifier: Apache-2.0
//! Access units out of the GStreamer child's byte stream.
//!
//! A pipe has no message boundaries, and an H.264 byte stream says where an access unit ends only
//! when the next one starts (one frame of added latency, a whole keepalive interval for a static
//! window). So the child packs the encoder's output as RTP (`rtph264pay`, marker bit on the last
//! packet of each access unit) framed by a 2-byte length (`rtpstreampay`, RFC 4571), and this
//! module undoes both: [`Rfc4571`] splits the packets, [`Depacketizer`] rebuilds Annex-B access
//! units (single NAL units, STAP-A, FU-A) and hands each one over when its marker packet
//! arrives.

/// Splits an RFC 4571 byte stream into packets.
#[derive(Debug, Default)]
pub struct Rfc4571 {
    buf: Vec<u8>,
}

impl Rfc4571 {
    /// Appends bytes and returns every complete packet.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut at = 0;
        while self.buf.len() >= at + 2 {
            let len = usize::from(u16::from_be_bytes([self.buf[at], self.buf[at + 1]]));
            if self.buf.len() < at + 2 + len {
                break;
            }
            out.push(self.buf[at + 2..at + 2 + len].to_vec());
            at += 2 + len;
        }
        self.buf.drain(..at);
        out
    }
}

/// The parts of an RTP packet this module reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RtpPacket<'a> {
    /// Marker bit.
    pub marker: bool,
    /// Sequence number.
    pub seq: u16,
    /// Timestamp (90 kHz).
    pub timestamp: u32,
    /// Payload (padding removed).
    pub payload: &'a [u8],
}

/// Parses an RTP packet (version 2, CSRCs and a header extension skipped, padding removed).
pub fn parse_rtp(p: &[u8]) -> Option<RtpPacket<'_>> {
    if p.len() < 12 || p[0] >> 6 != 2 {
        return None;
    }
    let cc = usize::from(p[0] & 0x0F);
    let mut off = 12 + 4 * cc;
    if p[0] & 0x10 != 0 {
        let ext = p.get(off + 2..off + 4)?;
        off += 4 + 4 * usize::from(u16::from_be_bytes([ext[0], ext[1]]));
    }
    let mut end = p.len();
    if p[0] & 0x20 != 0 {
        end = end.checked_sub(usize::from(*p.last()?))?;
    }
    if off > end {
        return None;
    }
    Some(RtpPacket {
        marker: p[1] & 0x80 != 0,
        seq: u16::from_be_bytes([p[2], p[3]]),
        timestamp: u32::from_be_bytes([p[4], p[5], p[6], p[7]]),
        payload: &p[off..end],
    })
}

const START: [u8; 4] = [0, 0, 0, 1];

/// Rebuilds Annex-B access units from H.264 RTP packets (RFC 6184, packetization mode 1).
#[derive(Debug, Default)]
pub struct Depacketizer {
    au: Vec<u8>,
    fu: Option<Vec<u8>>,
    next_seq: Option<u16>,
    damaged: bool,
}

impl Depacketizer {
    /// Feeds one RTP packet; returns the access unit when the packet ends one. An access unit
    /// that lost a packet (sequence gap, broken fragment) is dropped, never delivered damaged.
    pub fn push(&mut self, packet: &[u8]) -> Option<Vec<u8>> {
        let p = parse_rtp(packet)?;
        if let Some(n) = self.next_seq
            && n != p.seq
        {
            self.damaged = true;
            self.fu = None;
        }
        self.next_seq = Some(p.seq.wrapping_add(1));
        self.payload(p.payload);
        if !p.marker {
            return None;
        }
        let au = std::mem::take(&mut self.au);
        let damaged = std::mem::replace(&mut self.damaged, false) || self.fu.take().is_some();
        (!damaged && !au.is_empty()).then_some(au)
    }

    fn nal(&mut self, nal: &[u8]) {
        if !nal.is_empty() {
            self.au.extend_from_slice(&START);
            self.au.extend_from_slice(nal);
        }
    }

    fn payload(&mut self, pl: &[u8]) {
        let Some(&first) = pl.first() else { return };
        match first & 0x1F {
            1..=23 => self.nal(pl),
            24 => {
                // STAP-A: 16-bit sizes.
                let mut rest = &pl[1..];
                while rest.len() >= 2 {
                    let n = usize::from(u16::from_be_bytes([rest[0], rest[1]]));
                    let Some(nal) = rest.get(2..2 + n) else {
                        self.damaged = true;
                        return;
                    };
                    self.nal(nal);
                    rest = &rest[2 + n..];
                }
            }
            28 => {
                let Some(&h) = pl.get(1) else {
                    self.damaged = true;
                    return;
                };
                let (start, end) = (h & 0x80 != 0, h & 0x40 != 0);
                if start {
                    if self.fu.is_some() {
                        self.damaged = true;
                    }
                    let mut v = vec![(first & 0xE0) | (h & 0x1F)];
                    v.extend_from_slice(&pl[2..]);
                    self.fu = Some(v);
                } else if let Some(v) = self.fu.as_mut() {
                    v.extend_from_slice(&pl[2..]);
                } else {
                    self.damaged = true;
                    return;
                }
                if end && let Some(v) = self.fu.take() {
                    self.nal(&v);
                }
            }
            _ => self.damaged = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rtp(seq: u16, marker: bool, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![0x80, if marker { 0xE0 } else { 0x60 }];
        v.extend_from_slice(&seq.to_be_bytes());
        v.extend_from_slice(&[0, 0, 0, 9, 1, 2, 3, 4]);
        v.extend_from_slice(payload);
        v
    }

    #[test]
    fn single_stap_and_fu_rebuild_one_access_unit() {
        let mut d = Depacketizer::default();
        let mut stap = vec![24];
        stap.extend_from_slice(&[0, 3, 0x67, 0x42, 0xE0]);
        stap.extend_from_slice(&[0, 2, 0x68, 0xCE]);
        assert!(d.push(&rtp(1, false, &stap)).is_none());
        assert!(d.push(&rtp(2, false, &[0x7C, 0x85, 0xAA])).is_none()); // FU-A start, IDR
        assert!(d.push(&rtp(3, false, &[0x7C, 0x05, 0xBB])).is_none());
        let au = d.push(&rtp(4, true, &[0x7C, 0x45, 0xCC])).unwrap();
        assert_eq!(
            au,
            [
                &[0, 0, 0, 1, 0x67, 0x42, 0xE0][..],
                &[0, 0, 0, 1, 0x68, 0xCE],
                &[0, 0, 0, 1, 0x65, 0xAA, 0xBB, 0xCC]
            ]
            .concat()
        );
        assert!(crate::h264::is_idr(&au));
        let p = d.push(&rtp(5, true, &[0x41, 0x9A])).unwrap();
        assert_eq!(p, vec![0, 0, 0, 1, 0x41, 0x9A]);
    }

    #[test]
    fn a_gap_drops_the_access_unit() {
        let mut d = Depacketizer::default();
        assert!(d.push(&rtp(1, false, &[0x7C, 0x85, 1])).is_none());
        assert!(
            d.push(&rtp(3, true, &[0x7C, 0x45, 3])).is_none(),
            "lost seq 2"
        );
        assert!(
            d.push(&rtp(4, true, &[0x41, 1])).is_some(),
            "next one is fine"
        );
    }

    #[test]
    fn rfc4571_splits_across_reads() {
        let mut f = Rfc4571::default();
        let stream = [&[0u8, 3, 1, 2, 3][..], &[0, 1, 9]].concat();
        assert!(f.push(&stream[..2]).is_empty());
        assert_eq!(f.push(&stream[2..6]), vec![vec![1, 2, 3]]);
        assert_eq!(f.push(&stream[6..]), vec![vec![9]]);
    }

    #[test]
    fn rtp_header_extensions_and_padding_are_skipped() {
        let mut p = vec![0xB0, 0x80, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0];
        p.extend_from_slice(&[0xBE, 0xDE, 0, 1, 1, 2, 3, 4]); // one-word extension
        p.extend_from_slice(&[0x41, 0x55, 0, 2]); // payload + 2 bytes padding
        let r = parse_rtp(&p).unwrap();
        assert!(r.marker);
        assert_eq!(r.payload, &[0x41, 0x55]);
        assert!(parse_rtp(&[0x40; 12]).is_none(), "version 1");
    }
}
