//! The visualizer's analysis (D-141 to D-143): pure, no window. `engine` is what every view draws
//! from, fed the audio heard; the pieces are the FFT, the bands, the loudness meter with its true
//! peak and DR14. `worker` runs the engine off the main thread.

pub mod bands;
pub mod dr;
pub mod engine;
pub mod fft;
pub mod loudness;
pub mod truepeak;
pub mod worker;

#[cfg(test)]
pub mod signal;
