//! Windows のメディア操作（System Media Transport Controls）。
//! キーボードのメディアキーで再生・一時停止・曲送りができ、音量を変えたときに出る Windows の表示に
//! 曲名・アーティスト・ジャケットが出る。ウィンドウがなくても動く（MediaPlayer の操作の口を借りる）。

use crate::AppState;
use crate::player::{self, PlayerState, PlayerView};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Playback::MediaPlayer;
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::{
    DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
};
use windows::core::HSTRING;

/// 見張りのスレッドを立てる。
pub fn start(app: &AppHandle) {
    // テストのときは、使っている人の Windows の表示に出さない。
    if mto_device::targets::test_root().is_some() {
        return;
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("mto-media".into())
        .spawn(move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_MULTITHREADED,
                );
            }
            if let Err(e) = run(&app) {
                eprintln!("Windows のメディア操作を使えません: {e}");
            }
        })
        .ok();
}

fn run(app: &AppHandle) -> windows::core::Result<()> {
    // MediaPlayer は音を出さない。操作の口（SMTC）だけを使う。
    let mp = MediaPlayer::new()?;
    mp.CommandManager()?.SetIsEnabled(false)?;
    let smtc = mp.SystemMediaTransportControls()?;
    smtc.SetIsPlayEnabled(true)?;
    smtc.SetIsPauseEnabled(true)?;
    smtc.SetIsNextEnabled(true)?;
    smtc.SetIsPreviousEnabled(true)?;
    smtc.SetIsStopEnabled(true)?;
    let app2 = app.clone();
    smtc.ButtonPressed(&TypedEventHandler::<
        SystemMediaTransportControls,
        SystemMediaTransportControlsButtonPressedEventArgs,
    >::new(move |_, args| {
        if let Some(b) = args.as_ref().and_then(|a| a.Button().ok()) {
            pressed(&app2, b);
        }
        Ok(())
    }))?;

    let mut shown: Option<String> = None;
    let mut playing = None;
    let mut timeline_at = Instant::now();
    let mut last_pos = 0u64;
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let v = player::player_state(app.state::<PlayerState>());
        let id = v.as_ref().and_then(|v| v.id.clone());
        if id != shown {
            match (&id, &v) {
                (Some(_), Some(v)) => {
                    let _ = describe(app, &smtc, v);
                    smtc.SetIsEnabled(true)?;
                }
                _ => {
                    smtc.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
                    smtc.DisplayUpdater()?.ClearAll()?;
                    smtc.SetIsEnabled(false)?;
                    playing = None;
                }
            }
            shown = id.clone();
            timeline_at = Instant::now() - Duration::from_secs(60);
        }
        let Some(v) = v.filter(|v| v.id.is_some()) else {
            continue;
        };
        if playing != Some(v.playing) {
            smtc.SetPlaybackStatus(if v.playing {
                MediaPlaybackStatus::Playing
            } else {
                MediaPlaybackStatus::Paused
            })?;
            playing = Some(v.playing);
            timeline_at = Instant::now() - Duration::from_secs(60);
        }
        // 位置は 5 秒ごとと、飛んだとき（移動・曲の頭へ）に知らせる。
        let jumped = v.pos_ms + 1000 < last_pos || v.pos_ms > last_pos + 2000;
        last_pos = v.pos_ms;
        if jumped || timeline_at.elapsed() >= Duration::from_secs(5) {
            let _ = timeline(&smtc, &v);
            timeline_at = Instant::now();
        }
    }
}

fn pressed(app: &AppHandle, b: SystemMediaTransportControlsButton) {
    let p = app.state::<PlayerState>();
    let playing = player::player_state(app.state::<PlayerState>()).is_some_and(|v| v.playing);
    let _ = match b {
        SystemMediaTransportControlsButton::Play if !playing => player::player_toggle(p),
        SystemMediaTransportControlsButton::Pause if playing => player::player_toggle(p),
        SystemMediaTransportControlsButton::Stop if playing => player::player_toggle(p),
        SystemMediaTransportControlsButton::Next => player::player_next(p),
        SystemMediaTransportControlsButton::Previous => player::player_prev(p),
        _ => Ok(None),
    };
}

/// 曲名・アーティスト・アルバム・ジャケット。
fn describe(
    app: &AppHandle,
    smtc: &SystemMediaTransportControls,
    v: &PlayerView,
) -> windows::core::Result<()> {
    let up = smtc.DisplayUpdater()?;
    up.ClearAll()?;
    up.SetType(MediaPlaybackType::Music)?;
    let music = up.MusicProperties()?;
    music.SetTitle(&HSTRING::from(v.title.as_str()))?;
    music.SetArtist(&HSTRING::from(v.artist.as_str()))?;
    let state = app.state::<AppState>();
    let album = v.album_key.as_ref().and_then(|k| {
        state
            .cached_library()
            .map(|(lib, albums)| (k.clone(), lib, albums))
    });
    if let Some((key, lib, albums)) = album
        && let Some(a) = albums.iter().find(|a| a.key == key)
    {
        music.SetAlbumTitle(&HSTRING::from(a.title.as_str()))?;
        music.SetAlbumArtist(&HSTRING::from(a.artist.as_str()))?;
        if let Some(bytes) = state.covers.as_ref().and_then(|c| c.get(&lib, a)) {
            let stream = InMemoryRandomAccessStream::new()?;
            let w = DataWriter::CreateDataWriter(&stream)?;
            w.WriteBytes(&bytes)?;
            w.StoreAsync()?.join()?;
            w.DetachStream()?;
            stream.Seek(0)?;
            up.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
        }
    }
    up.Update()
}

fn timeline(smtc: &SystemMediaTransportControls, v: &PlayerView) -> windows::core::Result<()> {
    // TimeSpan は 100 ナノ秒単位。
    let span = |ms: u64| TimeSpan {
        duration: ms as i64 * 10_000,
    };
    let t = SystemMediaTransportControlsTimelineProperties::new()?;
    t.SetStartTime(span(0))?;
    t.SetMinSeekTime(span(0))?;
    t.SetEndTime(span(v.len_ms))?;
    t.SetMaxSeekTime(span(v.len_ms))?;
    t.SetPosition(span(v.pos_ms.min(v.len_ms)))?;
    smtc.UpdateTimelineProperties(&t)
}
