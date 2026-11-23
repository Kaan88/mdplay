//! Opus-in-Ogg (.opus) decoding into a playable buffer.
use rodio::buffer::SamplesBuffer;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

pub fn is_opus(p: &Path) -> bool {
    p.extension().map(|e| e.eq_ignore_ascii_case("opus")).unwrap_or(false)
}

pub fn decode(p: &Path) -> Option<SamplesBuffer<i16>> {
    let mut rd = ogg::PacketReader::new(BufReader::new(File::open(p).ok()?));
    let head = rd.read_packet().ok()??;
    if head.data.len() < 19 || &head.data[0..8] != b"OpusHead" { return None; }
    let ch = if head.data[9] >= 2 { 2u16 } else { 1 };
    let pre_skip = u16::from_le_bytes([head.data[10], head.data[11]]) as usize;
    let _tags = rd.read_packet().ok()??;
    let chans = if ch == 2 { opus::Channels::Stereo } else { opus::Channels::Mono };
    let mut dec = opus::Decoder::new(48000, chans).ok()?;
    let mut out: Vec<i16> = Vec::new();
    let mut frame = vec![0i16; 5760 * ch as usize];
    while let Ok(Some(pkt)) = rd.read_packet() {
        if let Ok(n) = dec.decode(&pkt.data, &mut frame, false) {
            out.extend_from_slice(&frame[..n * ch as usize]);
        }
    }
    let skip = (pre_skip * ch as usize).min(out.len());
    out.drain(..skip);
    Some(SamplesBuffer::new(ch, 48000, out))
}
