//! Music Take-Out (MTO) のデバイス層。
//!
//! 機器は3通りの見え方をする。
//! - USB ストレージ（MSC）: ドライブ文字が付く。DAP や SD カードの多く。
//! - MTP: ドライブ文字が付かない。Android スマホの多く。
//! - モバイル連携: Windows が `CrossDevice` の下に見せるスマホのフォルダ（無線）。
//! - AOA: Android スマホを USB のアクセサリーモードに切り替え、スマホ側の MTO アプリと話す。

#[cfg(windows)]
pub mod aoa;
#[cfg(windows)]
pub mod cdrom;
#[cfg(windows)]
pub mod eject;
#[cfg(windows)]
pub mod msc;
#[cfg(windows)]
pub mod mtp;
#[cfg(windows)]
pub mod phonelink;
#[cfg(windows)]
pub mod storage;
#[cfg(windows)]
pub mod targets;
#[cfg(windows)]
mod wstr;
