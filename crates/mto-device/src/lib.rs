//! Music Take-Out (MTO) のデバイス層。
//!
//! 機器は2通りの見え方をする。
//! - USB ストレージ（MSC）: ドライブ文字が付く。DAP や SD カードの多く。
//! - MTP: ドライブ文字が付かない。Android スマホの多く。

#[cfg(windows)]
pub mod cdrom;
#[cfg(windows)]
pub mod msc;
#[cfg(windows)]
pub mod mtp;
#[cfg(windows)]
pub mod storage;
#[cfg(windows)]
pub mod targets;
#[cfg(windows)]
mod wstr;
