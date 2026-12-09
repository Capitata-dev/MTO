//! 再生のサンプリング周波数の変換。曲は元の周波数のままほどき、出力の周波数との違いを
//! rubato（FFT を使う同期型）で埋める。2ch の f32 をインターリーブのまま受け渡す。
//!
//! - 変換器の遅れ（先頭の無音）は捨て、曲の終わりは足りない分だけ無音を流して押し出す。
//!   そのため出力の長さは「入力の長さ × 周波数の比」にそろい、曲と曲の間に隙間や重なりができない。

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{
    Async, Fft, FixedAsync, FixedSync, Indexing, Resampler, SincInterpolationParameters,
    SincInterpolationType, WindowFunction,
};

const CH: usize = 2;
const CHUNK: usize = 1024;

pub struct Converter {
    inner: Box<dyn Resampler<f32>>,
    ratio: f64,
    /// まだ変換していない入力（インターリーブ）。
    pending: Vec<f32>,
    out: Vec<f32>,
    /// 先頭で捨てる残りのフレーム数（変換器の遅れ）。
    skip: usize,
    frames_in: u64,
    frames_out: u64,
}

impl Converter {
    /// 周波数が同じなら変換はいらないので None。
    /// `best` なら長い sinc フィルターで変換する（標準は FFT。どちらも同期型で、長さは比のとおり）。
    pub fn new(from: u32, to: u32, best: bool) -> Option<Self> {
        if from == to || from == 0 || to == 0 {
            return None;
        }
        let inner: Box<dyn Resampler<f32>> = if best {
            let params = SincInterpolationParameters::new(256, WindowFunction::BlackmanHarris2)
                .oversampling_factor(256)
                .interpolation(SincInterpolationType::Cubic);
            Box::new(
                Async::<f32>::new_sinc(
                    to as f64 / from as f64,
                    1.0,
                    &params,
                    CHUNK,
                    CH,
                    FixedAsync::Input,
                )
                .ok()?,
            )
        } else {
            Box::new(Fft::<f32>::new(from as usize, to as usize, CHUNK, CH, FixedSync::Input).ok()?)
        };
        let skip = inner.output_delay();
        let out = vec![0.0; inner.output_frames_max() * CH];
        Some(Self {
            ratio: to as f64 / from as f64,
            inner,
            pending: Vec::with_capacity(CHUNK * CH * 2),
            out,
            skip,
            frames_in: 0,
            frames_out: 0,
        })
    }

    /// 入力を渡す。変換できた分を `emit` に渡す（何度か呼ぶことがある）。`emit` が false を返したらやめる。
    pub fn push(&mut self, samples: &[f32], emit: &mut dyn FnMut(&[f32]) -> bool) -> bool {
        self.pending.extend_from_slice(samples);
        self.frames_in += (samples.len() / CH) as u64;
        loop {
            let need = self.inner.input_frames_next();
            if self.pending.len() / CH < need {
                return true;
            }
            if !self.run(need, None, emit) {
                return false;
            }
            self.pending.drain(..need * CH);
        }
    }

    /// 曲の終わり。残りを変換し、遅れの分を無音で押し出す。
    pub fn finish(&mut self, emit: &mut dyn FnMut(&[f32]) -> bool) -> bool {
        let want = (self.frames_in as f64 * self.ratio).round() as u64;
        let mut guard = 0;
        while self.frames_out < want && guard < 64 {
            guard += 1;
            let need = self.inner.input_frames_next();
            let have = (self.pending.len() / CH).min(need);
            self.pending.resize(need * CH, 0.0);
            let idx = Indexing::new().partial_len(have);
            if !self.run_limited(need, Some(&idx), want, emit) {
                return false;
            }
            self.pending.clear();
        }
        true
    }

    fn run(
        &mut self,
        need: usize,
        idx: Option<&Indexing>,
        emit: &mut dyn FnMut(&[f32]) -> bool,
    ) -> bool {
        self.run_limited(need, idx, u64::MAX, emit)
    }

    fn run_limited(
        &mut self,
        need: usize,
        idx: Option<&Indexing>,
        limit: u64,
        emit: &mut dyn FnMut(&[f32]) -> bool,
    ) -> bool {
        let max = self.out.len() / CH;
        let (Ok(input), Ok(mut output)) = (
            InterleavedSlice::new(&self.pending[..need * CH], CH, need),
            InterleavedSlice::new_mut(&mut self.out[..], CH, max),
        ) else {
            return false;
        };
        let Ok((_, n)) = self.inner.process_into_buffer(&input, &mut output, idx) else {
            return false;
        };
        let drop = self.skip.min(n);
        self.skip -= drop;
        let room = limit.saturating_sub(self.frames_out) as usize;
        let take = (n - drop).min(room);
        if take == 0 {
            return true;
        }
        self.frames_out += take as u64;
        emit(&self.out[drop * CH..(drop + take) * CH])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn convert(from: u32, to: u32, frames: usize) -> Vec<f32> {
        convert_with(from, to, frames, false)
    }

    fn convert_with(from: u32, to: u32, frames: usize, best: bool) -> Vec<f32> {
        let mut c = Converter::new(from, to, best).unwrap();
        let input: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let v = (i as f32 * 440.0 * std::f32::consts::TAU / from as f32).sin() * 0.5;
                [v, v]
            })
            .collect();
        let mut out = Vec::new();
        for part in input.chunks(777 * CH) {
            assert!(c.push(part, &mut |s| {
                out.extend_from_slice(s);
                true
            }));
        }
        assert!(c.finish(&mut |s| {
            out.extend_from_slice(s);
            true
        }));
        out
    }

    #[test]
    fn same_rate_needs_no_converter() {
        assert!(Converter::new(48_000, 48_000, true).is_none());
    }

    #[test]
    fn output_length_follows_the_ratio() {
        for (from, to, frames) in [
            (44_100, 48_000, 44_100),
            (96_000, 48_000, 30_000),
            (48_000, 44_100, 1_000),
        ] {
            let out = convert(from, to, frames);
            let want = (frames as f64 * to as f64 / from as f64).round() as usize;
            assert_eq!(out.len() / CH, want, "{from} -> {to}");
        }
    }

    #[test]
    fn delay_is_trimmed_so_the_wave_starts_at_once() {
        let out = convert(44_100, 48_000, 44_100);
        // 先頭が無音でなく、元の波（0 から上がる正弦波）がすぐ始まる。
        let early = out[..200 * CH].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(early > 0.2, "{early}");
        // 音量も保たれる。
        let peak = out.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.5).abs() < 0.05, "{peak}");
    }

    #[test]
    fn best_quality_keeps_length_and_starts_at_once() {
        for (from, to, frames) in [(44_100, 192_000, 44_100), (96_000, 48_000, 30_000)] {
            let out = convert_with(from, to, frames, true);
            let want = (frames as f64 * to as f64 / from as f64).round() as usize;
            assert_eq!(out.len() / CH, want, "{from} -> {to}");
        }
        let out = convert_with(44_100, 96_000, 44_100, true);
        let early = out[..400 * CH].iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!(early > 0.2, "{early}");
        let peak = out.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.5).abs() < 0.05, "{peak}");
    }
}
