//! Windows の通知（トースト）。アプリが前に出ていないときに、画面の右下に出す。
//!
//! インストールしないで動かすアプリは、通知を出す名前（AppUserModelID）を
//! `HKCU\Software\Classes\AppUserModelId\<ID>` に置いておく必要がある。起動のたびに書く。
//! 通知のボタンや本文を押すと、`toast` のイベントで画面に知らせ、ウィンドウを前に出す。

use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::core::{HSTRING, IInspectable, Interface};

/// 通知を出す名前。tauri.conf.json の identifier と同じ。
const AUMID: &str = "dev.capitata.musictakeout";
const DISPLAY_NAME: &str = "Music Take-Out";

/// 押されるまで、出した通知を持っておく（離すと押したときの知らせが届かない）。
static LIVE: Mutex<Vec<(String, ToastNotification)>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, Deserialize)]
pub struct ToastButton {
    /// 押したときに画面へ返す文字列。
    pub id: String,
    pub label: String,
}

#[derive(Clone, Serialize)]
struct ToastEvent {
    tag: String,
    /// 押したボタンの id。本文を押したときは "open"。
    action: String,
}

/// 起動のときに一度呼ぶ。通知を出す名前を Windows に知らせる。
pub fn register() {
    let key = HSTRING::from(format!("Software\\Classes\\AppUserModelId\\{AUMID}"));
    let name: Vec<u16> = DISPLAY_NAME.encode_utf16().chain([0]).collect();
    unsafe {
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &key,
            &HSTRING::from("DisplayName"),
            REG_SZ.0,
            Some(name.as_ptr().cast()),
            (name.len() * 2) as u32,
        );
        let _ = SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(AUMID));
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 通知を出す。同じ `tag` の通知があれば置き換える。
pub fn show(
    app: &AppHandle,
    tag: &str,
    title: &str,
    body: &str,
    buttons: &[ToastButton],
) -> windows::core::Result<()> {
    // テストのときは画面に出さず、設定の隣のファイルに 1 行ずつ書く（tools/e2e が読んで確かめる）。
    if mto_device::targets::test_root().is_some() {
        let log =
            mto_core::settings::Settings::default_path().with_file_name("test-notifications.log");
        let line = format!("{tag}\t{title}\t{body}\n");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
        let _ = (app, buttons);
        return Ok(());
    }
    let mut xml = format!(
        r#"<toast launch="open"><visual><binding template="ToastGeneric"><text>{}</text>"#,
        esc(title)
    );
    if !body.is_empty() {
        xml += &format!("<text>{}</text>", esc(body));
    }
    xml += "</binding></visual>";
    if !buttons.is_empty() {
        xml += "<actions>";
        for b in buttons {
            xml += &format!(
                r#"<action content="{}" arguments="{}" activationType="foreground"/>"#,
                esc(&b.label),
                esc(&b.id)
            );
        }
        xml += "</actions>";
    }
    xml += "</toast>";

    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from(tag))?;
    let app2 = app.clone();
    let tag2 = tag.to_string();
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
        move |_, args| {
            let action = args
                .as_ref()
                .and_then(|a| a.cast::<ToastActivatedEventArgs>().ok())
                .and_then(|a| a.Arguments().ok())
                .map(|s| s.to_string_lossy())
                .unwrap_or_else(|| "open".into());
            if let Some(w) = app2.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            let _ = app2.emit(
                "toast",
                ToastEvent {
                    tag: tag2.clone(),
                    action,
                },
            );
            Ok(())
        },
    ))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID))?.Show(&toast)?;
    let mut live = LIVE.lock().unwrap();
    live.retain(|(t, _)| t != tag);
    live.push((tag.to_string(), toast));
    if live.len() > 16 {
        live.remove(0);
    }
    Ok(())
}

/// 同じ `tag` の通知を消す（同期が終わって「同期中」を消すときなど）。
pub fn hide(tag: &str) {
    let mut live = LIVE.lock().unwrap();
    if let Some(i) = live.iter().position(|(t, _)| t == tag) {
        let (_, toast) = live.remove(i);
        if let Ok(n) = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID)) {
            let _ = n.Hide(&toast);
        }
    }
}
