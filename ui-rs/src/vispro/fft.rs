//! A real FFT of a power-of-two size, in f32, with its tables made once (D-141: no dependency).
//! The real input of `n` samples is packed as `n / 2` complex ones, transformed by an iterative
//! radix-2 FFT, and split into the `n / 2 + 1` bins of the real transform.

/// A complex number, as the transform holds it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct C32 {
    pub re: f32,
    pub im: f32,
}

impl C32 {
    pub const ZERO: C32 = C32 { re: 0.0, im: 0.0 };

    pub fn new(re: f32, im: f32) -> C32 {
        C32 { re, im }
    }

    /// |z|².
    pub fn norm_sqr(self) -> f32 {
        self.re * self.re + self.im * self.im
    }

    fn mul(self, o: C32) -> C32 {
        C32::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }

    fn add(self, o: C32) -> C32 {
        C32::new(self.re + o.re, self.im + o.im)
    }

    fn sub(self, o: C32) -> C32 {
        C32::new(self.re - o.re, self.im - o.im)
    }

    fn conj(self) -> C32 {
        C32::new(self.re, -self.im)
    }
}

/// The smallest and largest sizes a plan is made for.
pub const MIN_N: usize = 16;
pub const MAX_N: usize = 1 << 16;

/// A plan for one size: its permutation and its twiddles, and a buffer, so a transform allocates
/// nothing.
pub struct RealFft {
    n: usize,
    /// The bit reversal of each index of the half-size complex transform.
    rev: Vec<u32>,
    /// e^(-2πi·j/(n/2)) for j below n/4: the complex transform's twiddles.
    tw: Vec<C32>,
    /// e^(-2πi·k/n) for k up to n/2: the split's.
    split: Vec<C32>,
    buf: Vec<C32>,
}

impl RealFft {
    /// A plan for `n` real samples: None unless `n` is a power of two from [`MIN_N`] to
    /// [`MAX_N`].
    pub fn new(n: usize) -> Option<RealFft> {
        if !n.is_power_of_two() || !(MIN_N..=MAX_N).contains(&n) {
            return None;
        }
        let m = n / 2;
        let bits = m.trailing_zeros();
        let rev = (0..m as u32)
            .map(|i| i.reverse_bits() >> (32 - bits))
            .collect();
        let turn = |k: usize, of: usize| {
            let a = -2.0 * std::f64::consts::PI * k as f64 / of as f64;
            C32::new(a.cos() as f32, a.sin() as f32)
        };
        let tw = (0..m / 2).map(|j| turn(j, m)).collect();
        let split = (0..=m).map(|k| turn(k, n)).collect();
        Some(RealFft {
            n,
            rev,
            tw,
            split,
            buf: vec![C32::ZERO; m],
        })
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.n
    }

    /// The transform of `input` (`len()` samples; a shorter one is padded with zeros, a longer
    /// one cut) into `out`, bins 0 to n/2 (`n / 2 + 1` of them; `out` shorter takes the first).
    /// X[k] = Σ x[j]·e^(-2πi·jk/n), unscaled.
    pub fn forward(&mut self, input: &[f32], out: &mut [C32]) {
        let m = self.n / 2;
        let at = |i: usize| input.get(i).copied().unwrap_or(0.0);
        for (i, r) in self.rev.iter().enumerate() {
            let j = *r as usize;
            self.buf[j] = C32::new(at(2 * i), at(2 * i + 1));
        }
        let mut size = 2;
        while size <= m {
            let half = size / 2;
            let step = m / size;
            for start in (0..m).step_by(size) {
                for k in 0..half {
                    let w = self.tw[k * step];
                    let a = self.buf[start + k];
                    let b = self.buf[start + k + half].mul(w);
                    self.buf[start + k] = a.add(b);
                    self.buf[start + k + half] = a.sub(b);
                }
            }
            size *= 2;
        }
        // Z[k] holds the even samples' transform E[k] plus i times the odd ones' O[k]:
        // E = (Z[k] + conj Z[m-k]) / 2, O = (Z[k] - conj Z[m-k]) / 2i, X[k] = E + w^k·O.
        for (k, slot) in out.iter_mut().enumerate().take(m + 1) {
            let z = self.buf[k % m];
            let zc = self.buf[(m - k % m) % m].conj();
            let e = z.add(zc);
            let d = z.sub(zc);
            // d / 2i = (d.im, -d.re) / 2
            let o = C32::new(d.im, -d.re);
            let x = e.add(self.split[k].mul(o));
            *slot = C32::new(x.re * 0.5, x.im * 0.5);
        }
    }
}

/// The periodic Hann window of `n` points: 0.5 − 0.5·cos(2πj/n). Its sum is n/2, so a sine of
/// amplitude A on a bin reads |X| = A·n/4.
pub fn hann(n: usize) -> Vec<f32> {
    (0..n)
        .map(|j| {
            let a = 2.0 * std::f64::consts::PI * j as f64 / n as f64;
            (0.5 - 0.5 * a.cos()) as f32
        })
        .collect()
}

/// The Hann window's equivalent noise bandwidth in bins: the sum of a tone's bin powers is this
/// times its peak bin's, wherever it falls.
pub const HANN_ENBW: f32 = 1.5;

#[cfg(test)]
mod tests;
