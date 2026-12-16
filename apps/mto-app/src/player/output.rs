//! 音の出口。共有モード（cpal）と排他モード（WASAPI を直接使う）。
//!
//! - 出口は専用のスレッドが持つ（Windows ではストリームを別のスレッドに渡せない）。
//! - 設定が変わると `OutCtl::turn` が増え、出口を閉じて開き直す。開けたら `opened` をそろえる。
//! - 排他モードで開けないとき（ほかのアプリが使っている、機器が許していない）は共有モードで開く。

use super::Shared;
use crate::{Res, err};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use ringbuf::HeapCons;
use ringbuf::traits::Consumer;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// 出口に頼むこと。
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Want {
    pub exclusive: bool,
    /// 出力のサンプリング周波数。None なら機器の周波数。
    pub rate: Option<u32>,
}

#[derive(Default)]
pub struct OutCtl {
    pub want: Want,
    /// 頼みごとの番号。変わったら開き直す。
    pub turn: u64,
    /// 開けた頼みごとの番号。
    pub opened: u64,
}

type Cons = Arc<Mutex<HeapCons<f32>>>;

/// テスト（tools/e2e）のときは音を出さない。再生は同じように進める（位置や次の曲への移り変わりを試せるように）。
fn silent() -> bool {
    static S: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *S.get_or_init(|| mto_device::targets::test_root().is_some())
}

/// 一時停止・再開で音を絞る・戻す長さ（秒）。いきなり途切れると「プツッ」と鳴るため。
const FADE_SECS: f32 = 0.03;

/// 2ch の f32 を `out` の長さだけ取り出す。一時停止中と足りない分は無音。音量を掛ける。
fn render(shared: &Shared, cons: &mut HeapCons<f32>, out: &mut [f32]) {
    let req = shared.flush_req.load(Ordering::Acquire);
    if req != shared.flush_ack.load(Ordering::Relaxed) {
        let n = cons.clear();
        shared.consumed.fetch_add(n as u64, Ordering::AcqRel);
        shared.flush_ack.store(req, Ordering::Release);
    }
    let target = if shared.paused.load(Ordering::Relaxed) {
        0.0
    } else {
        1.0
    };
    let mut level = f32::from_bits(shared.level.load(Ordering::Relaxed));
    if target == 0.0 && level <= 0.0 {
        out.fill(0.0);
        return;
    }
    let got = cons.pop_slice(out);
    shared.consumed.fetch_add(got as u64, Ordering::AcqRel);
    // つまみの位置の 2 乗を掛ける（耳に自然な変わり方に近い）。
    let v = shared.volume();
    let gain = if silent() { 0.0 } else { v * v };
    let rate = shared.rate.load(Ordering::Relaxed).max(8000) as f32;
    let step = 1.0 / (rate * FADE_SECS);
    for frame in out[..got].chunks_mut(2) {
        if level != target {
            level = if target > level {
                (level + step).min(1.0)
            } else {
                (level - step).max(0.0)
            };
        }
        for s in frame {
            *s *= gain * level;
        }
    }
    shared.level.store(level.to_bits(), Ordering::Relaxed);
    out[got..].fill(0.0);
}

/// 開けたことを知らせる。
fn opened(shared: &Shared, rate: u32, exclusive: bool, turn: u64) {
    shared.rate.store(rate as u64, Ordering::Relaxed);
    shared.exclusive_on.store(exclusive, Ordering::Relaxed);
    shared.out.lock().unwrap().opened = turn;
    shared.out_cv.notify_all();
}

/// 頼みごとが変わるまで待つ。
fn wait_change(shared: &Shared, turn: u64) {
    let mut o = shared.out.lock().unwrap();
    while o.turn == turn {
        o = shared.out_cv.wait(o).unwrap();
    }
}

/// 出口のスレッドを立てる。最初に開けたら（または開けなかったら）戻る。
pub fn spawn(shared: Arc<Shared>, cons: HeapCons<f32>) -> Res<()> {
    let cons: Cons = Arc::new(Mutex::new(cons));
    let (tx, rx) = std::sync::mpsc::channel::<Res<()>>();
    std::thread::Builder::new()
        .name("mto-audio".into())
        .spawn(move || {
            let mut tx = Some(tx);
            loop {
                let (want, turn) = {
                    let o = shared.out.lock().unwrap();
                    (o.want, o.turn)
                };
                #[cfg(windows)]
                // テストのときは、使っている人の機器を占有しないよう共有モードで開く。
                if want.exclusive && !silent() {
                    match exclusive::Exclusive::open(want.rate) {
                        Ok(mut ex) => {
                            opened(&shared, ex.rate, true, turn);
                            if let Some(tx) = tx.take() {
                                let _ = tx.send(Ok(()));
                            }
                            match ex.run(&shared, &cons, turn) {
                                Ok(()) => continue,
                                Err(e) => eprintln!("排他モードの出力が止まりました: {e}"),
                            }
                        }
                        Err(e) => eprintln!("排他モードで開けません: {e}"),
                    }
                }
                match open_shared(want.rate, shared.clone(), cons.clone()) {
                    Ok((stream, rate)) => {
                        opened(&shared, rate, false, turn);
                        if let Some(tx) = tx.take() {
                            let _ = tx.send(Ok(()));
                        }
                        wait_change(&shared, turn);
                        drop(stream);
                    }
                    Err(e) => {
                        if let Some(tx) = tx.take() {
                            let _ = tx.send(Err(e));
                            return;
                        }
                        eprintln!("音を出す機器を開けません: {e}");
                        // 開けなかったことも知らせる（待っている側を止めないため）。
                        opened(
                            &shared,
                            shared.rate.load(Ordering::Relaxed) as u32,
                            false,
                            turn,
                        );
                        wait_change(&shared, turn);
                    }
                }
            }
        })
        .map_err(err)?;
    rx.recv().map_err(err)?
}

// ---- 共有モード ----

fn open_shared(rate: Option<u32>, shared: Arc<Shared>, cons: Cons) -> Res<(cpal::Stream, u32)> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or(mto_core::msg!(
        "音を出す機器が見つかりません",
        "No audio output device found"
    ))?;
    let mut supported = device.default_output_config().map_err(err)?;
    // 周波数を指定されたら、機器が受けられるときだけ使う（共有モードでは Windows の設定の周波数だけのことが多い）。
    if let Some(r) = rate
        && r != supported.sample_rate()
        && let Ok(list) = device.supported_output_configs()
    {
        let want_format = supported.sample_format();
        let mut found = None;
        for c in list {
            if c.min_sample_rate() <= r && r <= c.max_sample_rate() {
                let better = found
                    .as_ref()
                    .is_none_or(|f: &cpal::SupportedStreamConfigRange| {
                        f.sample_format() != want_format && c.sample_format() == want_format
                    });
                if better {
                    found = Some(c);
                }
            }
        }
        if let Some(c) = found {
            supported = c.with_sample_rate(r);
        }
    }
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let rate = config.sample_rate;
    let stream = match format {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, cons, shared),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, cons, shared),
        cpal::SampleFormat::I32 => build::<i32>(&device, &config, cons, shared),
        cpal::SampleFormat::U16 => build::<u16>(&device, &config, cons, shared),
        f => Err(mto_core::msg!(
            "この出力の形式には対応していません: {f}",
            "Unsupported output format: {f}"
        )),
    }?;
    stream.play().map_err(err)?;
    Ok((stream, rate))
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    cons: Cons,
    shared: Arc<Shared>,
) -> Res<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let mut buf = vec![0f32; 8192];
    device
        .build_output_stream(
            *config,
            move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
                let mut cons = cons.lock().unwrap();
                for frames in out.chunks_mut(channels * (buf.len() / 2)) {
                    let n = frames.len() / channels;
                    render(&shared, &mut cons, &mut buf[..n * 2]);
                    for (i, frame) in frames.chunks_mut(channels).enumerate() {
                        let (l, r) = (buf[i * 2], buf[i * 2 + 1]);
                        for (c, s) in frame.iter_mut().enumerate() {
                            // 3ch 以上の機器では、左右だけに出す。1ch なら混ぜる。
                            let v = match (channels, c) {
                                (1, _) => (l + r) * 0.5,
                                (_, 0) => l,
                                (_, 1) => r,
                                _ => 0.0,
                            };
                            *s = T::from_sample(v);
                        }
                    }
                }
            },
            |e| eprintln!("再生のストリーム: {e}"),
            None,
        )
        .map_err(err)
}

// ---- 排他モード ----

#[cfg(windows)]
mod exclusive {
    use super::{Cons, Shared, render};
    use wasapi::{
        AudioClient, AudioRenderClient, DeviceEnumerator, Direction, Handle, SampleType,
        StreamMode, WaveFormat, calculate_period_100ns,
    };

    /// 機器に渡す形。
    #[derive(Clone, Copy)]
    enum Sample {
        F32,
        /// 32 ビットの入れ物（有効なビットが 24 でも、上から詰めて書けばよい）。
        I32,
        I24,
        I16,
    }

    pub struct Exclusive {
        client: AudioClient,
        render: AudioRenderClient,
        event: Handle,
        sample: Sample,
        pub rate: u32,
        buf: Vec<f32>,
        bytes: Vec<u8>,
    }

    fn s(e: impl std::fmt::Display) -> String {
        e.to_string()
    }

    impl Exclusive {
        /// 既定の出力を排他モードで開く。`rate` を受けられなければ機器の周波数で開く。
        pub fn open(rate: Option<u32>) -> Result<Self, String> {
            let _ = wasapi::initialize_mta();
            let en = DeviceEnumerator::new().map_err(s)?;
            let dev = en.get_default_device(Direction::Render).map_err(s)?;
            let mut client = dev.get_iaudioclient().map_err(s)?;
            let device_rate = dev
                .get_device_format()
                .map(|f| f.get_samplespersec())
                .or_else(|_| client.get_mixformat().map(|f| f.get_samplespersec()))
                .unwrap_or(48_000);
            let mut rates = Vec::new();
            if let Some(r) = rate {
                rates.push(r);
            }
            if !rates.contains(&device_rate) {
                rates.push(device_rate);
            }
            // DAC がそのまま受けやすい整数の形から試す。
            let kinds = [
                (32, 32, SampleType::Int, Sample::I32),
                (32, 24, SampleType::Int, Sample::I32),
                (24, 24, SampleType::Int, Sample::I24),
                (16, 16, SampleType::Int, Sample::I16),
                (32, 32, SampleType::Float, Sample::F32),
            ];
            let mut chosen = None;
            'outer: for &r in &rates {
                for (store, valid, ty, sample) in kinds {
                    let f = WaveFormat::new(store, valid, ty, r as usize, 2, None);
                    if let Ok(f) = client.is_supported_exclusive_with_quirks(&f) {
                        chosen = Some((f, sample, r));
                        break 'outer;
                    }
                }
            }
            let (format, sample, rate) = chosen.ok_or(mto_core::msg!(
                "機器が受けられる形がありません",
                "The device accepts no supported format"
            ))?;
            let (_, min) = client.get_device_period().map_err(s)?;
            // 10 ミリ秒くらい（機器の最小より短くはしない）。
            let period = client
                .calculate_aligned_period_near(min.max(100_000), Some(128), &format)
                .map_err(s)?;
            let mode = StreamMode::EventsExclusive { period_hns: period };
            if client
                .initialize_client(&format, Direction::Render, mode, None)
                .is_err()
            {
                // 区切りの長さが合わないときは、機器の言う長さで開き直す。
                let frames = client.get_buffer_size().map_err(s)?;
                let period = calculate_period_100ns(frames as i64, rate as i64);
                client = dev.get_iaudioclient().map_err(s)?;
                client
                    .initialize_client(
                        &format,
                        Direction::Render,
                        StreamMode::EventsExclusive { period_hns: period },
                        None,
                    )
                    .map_err(s)?;
            }
            let event = client.set_get_eventhandle().map_err(s)?;
            let render = client.get_audiorenderclient().map_err(s)?;
            Ok(Self {
                client,
                render,
                event,
                sample,
                rate,
                buf: Vec::new(),
                bytes: Vec::new(),
            })
        }

        /// 頼みごとが変わるまで流す。
        pub fn run(&mut self, shared: &Shared, cons: &Cons, turn: u64) -> Result<(), String> {
            let n = self.client.get_available_space_in_frames().map_err(s)?;
            self.write(shared, cons, n as usize)?;
            self.client.start_stream().map_err(s)?;
            let result = loop {
                if shared.out.lock().unwrap().turn != turn {
                    break Ok(());
                }
                if let Err(e) = self.event.wait_for_event(1000) {
                    break Err(s(e));
                }
                let n = match self.client.get_available_space_in_frames() {
                    Ok(n) => n,
                    Err(e) => break Err(s(e)),
                };
                if let Err(e) = self.write(shared, cons, n as usize) {
                    break Err(e);
                }
            };
            let _ = self.client.stop_stream();
            result
        }

        fn write(&mut self, shared: &Shared, cons: &Cons, frames: usize) -> Result<(), String> {
            if frames == 0 {
                return Ok(());
            }
            self.buf.resize(frames * 2, 0.0);
            render(shared, &mut cons.lock().unwrap(), &mut self.buf);
            self.bytes.clear();
            for &v in &self.buf {
                let v = v.clamp(-1.0, 1.0);
                match self.sample {
                    Sample::F32 => self.bytes.extend_from_slice(&v.to_le_bytes()),
                    Sample::I32 => self
                        .bytes
                        .extend_from_slice(&((v as f64 * 2_147_483_647.0) as i32).to_le_bytes()),
                    Sample::I24 => {
                        let x = (v as f64 * 8_388_607.0) as i32;
                        self.bytes.extend_from_slice(&x.to_le_bytes()[..3]);
                    }
                    Sample::I16 => self
                        .bytes
                        .extend_from_slice(&((v * 32_767.0) as i16).to_le_bytes()),
                }
            }
            self.render.write_to_device(&self.bytes, None).map_err(s)
        }
    }
}
