//! 利用者に見せる文の言語。アプリの画面が起動したときに決める（画面と同じ言語にする）。
//! 決める前は日本語。

use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

/// 英語にするか。
pub fn set_english(en: bool) {
    EN.store(en, Ordering::Relaxed);
}

/// 今の言語が英語か。
pub fn english() -> bool {
    EN.load(Ordering::Relaxed)
}

/// 日本語と英語の文から、今の言語の方を選ぶ。`{name}` のように変数をそのまま書ける。
///
/// ```
/// let n = 3;
/// let s = mto_core::msg!("{n}曲", "{n} songs");
/// assert_eq!(s, "3曲");
/// ```
#[macro_export]
macro_rules! msg {
    ($ja:literal, $en:literal $(,)?) => {
        if $crate::lang::english() { format!($en) } else { format!($ja) }
    };
    ($ja:literal, $en:literal, $($arg:tt)+) => {
        if $crate::lang::english() { format!($en, $($arg)+) } else { format!($ja, $($arg)+) }
    };
}
