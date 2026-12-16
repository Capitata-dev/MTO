//! USB ストレージ（ドライブ文字の付く機器）を、Windows の「安全な取り外し」と同じ方法で取り外す。
//!
//! ドライブ文字のボリュームから、そのディスクの番号を引き、同じ番号のディスクを探して、
//! その親（USB の機器）に取り外しを頼む。ほかのアプリがファイルを開いていると、Windows が断る。

use crate::wstr::{from_wide, to_wide};
use std::io;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent,
    CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CM_Request_Device_EjectW, CR_SUCCESS,
    PNP_VETO_TYPE,
};
use windows::Win32::Devices::Properties::{DEVPKEY_Device_InstanceId, DEVPROPTYPE};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER,
};
use windows::core::PCWSTR;

/// `F:` のような文字のドライブを取り外す。
pub fn eject_drive(letter: &str) -> io::Result<()> {
    let want = device_number(&format!(r"\\.\{}", letter.trim_end_matches('\\')))?;
    let disk = find_disk(want)?;
    let mut parent = 0u32;
    // SAFETY: 出力先は自分の変数。
    if unsafe { CM_Get_Parent(&mut parent, disk, 0) } != CR_SUCCESS {
        return Err(io::Error::other("CM_Get_Parent"));
    }
    // 開いたばかりのファイルが閉じきるまで少しかかることがあるので、3 回まで頼む。
    let mut last = String::new();
    for _ in 0..3 {
        let mut veto = PNP_VETO_TYPE::default();
        let mut name = [0u16; 260];
        // SAFETY: 出力先は自分の変数と配列。
        let r = unsafe { CM_Request_Device_EjectW(parent, Some(&mut veto), Some(&mut name), 0) };
        if r == CR_SUCCESS && veto.0 == 0 {
            return Ok(());
        }
        last = from_wide(&name);
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    Err(io::Error::new(
        io::ErrorKind::ResourceBusy,
        if last.is_empty() {
            mto_core::msg!(
                "使用中のため取り外せません",
                "It's in use, so it can't be ejected"
            )
        } else {
            mto_core::msg!(
                "使用中のため取り外せません（{last}）",
                "It's in use, so it can't be ejected ({last})"
            )
        },
    ))
}

fn open(path: &str) -> io::Result<HANDLE> {
    let w = to_wide(path);
    // SAFETY: パスは NUL で終わる。中身は読み書きしない（番号を聞くだけ）。
    unsafe {
        CreateFileW(
            PCWSTR(w.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .map_err(|e| io::Error::other(e.to_string()))
}

/// ボリュームやディスクの番号（種類と番号の組）。
fn device_number(path: &str) -> io::Result<(u32, u32)> {
    let h = open(path)?;
    let mut n = STORAGE_DEVICE_NUMBER::default();
    let mut got = 0u32;
    // SAFETY: 出力先は STORAGE_DEVICE_NUMBER の大きさ。
    let r = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_GET_DEVICE_NUMBER,
            None,
            0,
            Some(&mut n as *mut _ as *mut _),
            std::mem::size_of::<STORAGE_DEVICE_NUMBER>() as u32,
            Some(&mut got),
            None,
        )
    };
    // SAFETY: 開いたハンドルを閉じる。
    unsafe {
        let _ = CloseHandle(h);
    }
    r.map_err(|e| io::Error::other(e.to_string()))?;
    Ok((n.DeviceType, n.DeviceNumber))
}

/// 番号の合うディスクの機器（devnode）を探す。
fn find_disk(want: (u32, u32)) -> io::Result<u32> {
    let mut len = 0u32;
    // SAFETY: 大きさを聞くだけ。
    unsafe {
        CM_Get_Device_Interface_List_SizeW(
            &mut len,
            &GUID_DEVINTERFACE_DISK,
            PCWSTR::null(),
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        );
    }
    let mut buf = vec![0u16; len as usize + 1];
    // SAFETY: 大きさを合わせた配列。
    if unsafe {
        CM_Get_Device_Interface_ListW(
            &GUID_DEVINTERFACE_DISK,
            PCWSTR::null(),
            &mut buf,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        )
    } != CR_SUCCESS
    {
        return Err(io::Error::other("CM_Get_Device_Interface_ListW"));
    }
    for path in buf.split(|&c| c == 0).filter(|s| !s.is_empty()) {
        let p = String::from_utf16_lossy(path);
        if device_number(&p).ok() != Some(want) {
            continue;
        }
        // ディスクの機器の ID から devnode を引く。
        let wp = to_wide(&p);
        let mut ty = DEVPROPTYPE::default();
        let mut id = [0u16; 512];
        let mut size = (id.len() * 2) as u32;
        // SAFETY: 出力先は自分の配列で、大きさを渡している。
        let r = unsafe {
            CM_Get_Device_Interface_PropertyW(
                PCWSTR(wp.as_ptr()),
                &DEVPKEY_Device_InstanceId,
                &mut ty,
                Some(id.as_mut_ptr() as *mut u8),
                &mut size,
                0,
            )
        };
        if r != CR_SUCCESS {
            continue;
        }
        let mut inst = 0u32;
        // SAFETY: id は NUL で終わる。
        if unsafe { CM_Locate_DevNodeW(&mut inst, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) }
            == CR_SUCCESS
        {
            return Ok(inst);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        mto_core::msg!(
            "取り外す機器が見つかりません",
            "Couldn't find the device to eject"
        ),
    ))
}
