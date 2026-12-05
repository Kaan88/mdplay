//! DR14, the TT Dynamic Range meter's figure: per channel, blocks of 3 s, each with its RMS
//! taken as √(2·mean(x²)) (so a sine's RMS is its peak) and its peak; the RMS of the loudest
//! 20% of blocks and the second-highest block peak; DR = 20·log10(peak₂ / RMS₂₀), the mean over
//! the first two channels. Fixed memory (D-142): the blocks' RMS go into a histogram of 0.05 dB
//! steps holding each step's count and sum of squares, and only the two highest peaks are kept.

const STEP_DB: f64 = 0.05;
const LO_DB: f64 = -150.0;
const HI_DB: f64 = 10.0;
const STEPS: usize = ((HI_DB - LO_DB) / STEP_DB) as usize;

#[derive(Clone)]
struct Channel {
    sum_sq: f64,
    peak: f32,
    count: Vec<u32>,
    sq: Vec<f64>,
    blocks: u64,
    peaks: [f32; 2],
}

impl Channel {
    fn new() -> Channel {
        Channel {
            sum_sq: 0.0,
            peak: 0.0,
            count: vec![0; STEPS],
            sq: vec![0.0; STEPS],
            blocks: 0,
            peaks: [0.0; 2],
        }
    }

    fn end_block(&mut self, n: usize) {
        if n == 0 {
            return;
        }
        let rms_sq = 2.0 * self.sum_sq / n as f64;
        let db = if rms_sq > 0.0 {
            10.0 * rms_sq.log10()
        } else {
            LO_DB
        };
        let i = (((db - LO_DB) / STEP_DB).floor().max(0.0) as usize).min(STEPS - 1);
        self.count[i] += 1;
        self.sq[i] += rms_sq;
        self.blocks += 1;
        let p = self.peak;
        if p > self.peaks[0] {
            self.peaks = [p, self.peaks[0]];
        } else if p > self.peaks[1] {
            self.peaks[1] = p;
        }
        self.sum_sq = 0.0;
        self.peak = 0.0;
    }

    fn dr(&self) -> Option<f64> {
        if self.blocks == 0 {
            return None;
        }
        let take = ((self.blocks as f64 * 0.2).floor() as u64).max(1);
        let mut need = take as f64;
        let mut sum = 0.0;
        for i in (0..STEPS).rev() {
            let c = self.count[i] as f64;
            if c == 0.0 {
                continue;
            }
            if c >= need {
                sum += self.sq[i] / c * need;
                break;
            }
            sum += self.sq[i];
            need -= c;
        }
        let rms = (sum / take as f64).sqrt();
        let pk2 = if self.blocks > 1 {
            self.peaks[1]
        } else {
            self.peaks[0]
        } as f64;
        (rms > 0.0 && pk2 > 0.0).then(|| (20.0 * (pk2 / rms).log10()).max(0.0))
    }
}

/// The meter over the first two channels.
#[derive(Clone)]
pub struct Dr14 {
    block: usize,
    filled: usize,
    chans: Vec<Channel>,
}

impl Dr14 {
    /// For audio at `rate` with `channels` (only the first two are measured).
    pub fn new(rate: u32, channels: usize) -> Dr14 {
        Dr14 {
            block: (rate as usize * 3).max(1),
            filled: 0,
            chans: (0..channels.clamp(1, 2)).map(|_| Channel::new()).collect(),
        }
    }

    /// One frame: its first channels' samples.
    pub fn push(&mut self, frame: &[f32]) {
        for (c, ch) in self.chans.iter_mut().enumerate() {
            let x = frame.get(c).copied().unwrap_or(0.0);
            ch.sum_sq += (x as f64) * (x as f64);
            ch.peak = ch.peak.max(x.abs());
        }
        self.filled += 1;
        if self.filled >= self.block {
            for ch in &mut self.chans {
                ch.end_block(self.filled);
            }
            self.filled = 0;
        }
    }

    /// The figure, from the whole blocks so far: the mean over the channels, unrounded.
    pub fn value(&self) -> Option<f64> {
        let v: Vec<f64> = self.chans.iter().filter_map(Channel::dr).collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    }

    #[cfg(test)]
    pub fn blocks(&self) -> u64 {
        self.chans.first().map_or(0, |c| c.blocks)
    }
}

#[cfg(test)]
mod tests;
