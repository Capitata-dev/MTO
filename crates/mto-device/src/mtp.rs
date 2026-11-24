//! Windows Portable Devices (WPD) 経由の機器。MTP の Android スマホなど。
//!
//! Windows は USB ストレージも WPD の機器として見せることがあるので、
//! ここに出る機器には MSC のドライブと同じものも混ざる。

use crate::wstr::from_wide;
use windows::Win32::Devices::PortableDevices::{IPortableDeviceManager, PortableDeviceManager};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::core::{PCWSTR, PWSTR, Result};

#[derive(Debug, Clone)]
pub struct PortableDevice {
    /// PnP のデバイス ID。WPD で機器を開くときに使う。
    pub pnp_id: String,
    pub friendly_name: String,
    pub manufacturer: String,
    pub description: String,
}

/// COM を使う前に呼ぶ。何度呼んでもよい。
pub fn init_com() {
    // すでに別のモードで初期化済みでも続行する。
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// WPD に見えている機器を全部返す。
pub fn list_devices() -> Result<Vec<PortableDevice>> {
    init_com();
    unsafe {
        let mgr: IPortableDeviceManager =
            CoCreateInstance(&PortableDeviceManager, None, CLSCTX_INPROC_SERVER)?;
        let mut count = 0u32;
        mgr.GetDevices(std::ptr::null_mut(), &mut count)?;
        let mut ids = vec![PWSTR::null(); count as usize];
        if count > 0 {
            mgr.GetDevices(ids.as_mut_ptr(), &mut count)?;
        }
        let mut out = Vec::new();
        for id in ids.into_iter().take(count as usize) {
            let pid = PCWSTR(id.0);
            let read = |f: &dyn Fn(PWSTR, *mut u32) -> Result<()>| -> String {
                let mut len = 0u32;
                if f(PWSTR::null(), &mut len).is_err() || len == 0 {
                    return String::new();
                }
                let mut buf = vec![0u16; len as usize];
                match f(PWSTR(buf.as_mut_ptr()), &mut len) {
                    Ok(()) => from_wide(&buf),
                    Err(_) => String::new(),
                }
            };
            out.push(PortableDevice {
                pnp_id: pid.to_string().unwrap_or_default(),
                friendly_name: read(&|b, l| mgr.GetDeviceFriendlyName(pid, b, l)),
                manufacturer: read(&|b, l| mgr.GetDeviceManufacturer(pid, b, l)),
                description: read(&|b, l| mgr.GetDeviceDescription(pid, b, l)),
            });
            CoTaskMemFree(Some(id.0 as *const _));
        }
        Ok(out)
    }
}

// ---- 機器を開いて中を見る ----

use windows::Win32::Devices::PortableDevices::{
    IEnumPortableDeviceObjectIDs, IPortableDevice, IPortableDeviceContent,
    IPortableDeviceProperties, IPortableDeviceValues, PortableDeviceFTM, PortableDeviceValues,
    WPD_CLIENT_NAME, WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT, WPD_FUNCTIONAL_CATEGORY_STORAGE,
    WPD_FUNCTIONAL_OBJECT_CATEGORY, WPD_OBJECT_CONTENT_TYPE, WPD_OBJECT_NAME,
    WPD_STORAGE_CAPACITY, WPD_STORAGE_FREE_SPACE_IN_BYTES,
};
use windows::core::w;

/// 機器の中の保存領域（内部共有ストレージ、SD カードなど）。
#[derive(Debug, Clone)]
pub struct Storage {
    /// WPD のオブジェクト ID。ファイルを読み書きするときの起点になる。
    pub object_id: String,
    pub name: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
}

/// 開いた WPD 機器。
pub struct Device {
    device: IPortableDevice,
    content: IPortableDeviceContent,
    props: IPortableDeviceProperties,
}

impl Device {
    /// PnP ID で機器を開く。
    pub fn open(pnp_id: &str) -> Result<Self> {
        init_com();
        unsafe {
            let device: IPortableDevice =
                CoCreateInstance(&PortableDeviceFTM, None, CLSCTX_INPROC_SERVER)?;
            let client: IPortableDeviceValues =
                CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER)?;
            client.SetStringValue(&WPD_CLIENT_NAME, w!("Music Take-Out"))?;
            let id = crate::wstr::to_wide(pnp_id);
            device.Open(PCWSTR(id.as_ptr()), &client)?;
            let content = device.Content()?;
            let props = content.Properties()?;
            Ok(Self { device, content, props })
        }
    }

    /// 親オブジェクトの直下にあるオブジェクト ID を返す。
    pub fn children(&self, parent_id: &str) -> Result<Vec<String>> {
        let parent = crate::wstr::to_wide(parent_id);
        let mut out = Vec::new();
        unsafe {
            let e: IEnumPortableDeviceObjectIDs =
                self.content
                    .EnumObjects(0, PCWSTR(parent.as_ptr()), None)?;
            loop {
                let mut ids = [PWSTR::null(); 32];
                let mut fetched = 0u32;
                let hr = e.Next(&mut ids, &mut fetched);
                for id in ids.iter().take(fetched as usize) {
                    out.push(id.to_string().unwrap_or_default());
                    CoTaskMemFree(Some(id.0 as *const _));
                }
                if hr.is_err() || fetched == 0 || hr.0 != 0 {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// 機器の保存領域を一覧する。
    pub fn storages(&self) -> Result<Vec<Storage>> {
        let mut out = Vec::new();
        for id in self.children("DEVICE")? {
            let wid = crate::wstr::to_wide(&id);
            let values = unsafe { self.props.GetValues(PCWSTR(wid.as_ptr()), None)? };
            unsafe {
                let is_functional = values
                    .GetGuidValue(&WPD_OBJECT_CONTENT_TYPE)
                    .is_ok_and(|g| g == WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT);
                let is_storage = values
                    .GetGuidValue(&WPD_FUNCTIONAL_OBJECT_CATEGORY)
                    .is_ok_and(|g| g == WPD_FUNCTIONAL_CATEGORY_STORAGE);
                if !(is_functional && is_storage) {
                    continue;
                }
                let name = match values.GetStringValue(&WPD_OBJECT_NAME) {
                    Ok(p) => {
                        let s = p.to_string().unwrap_or_default();
                        CoTaskMemFree(Some(p.0 as *const _));
                        s
                    }
                    Err(_) => String::new(),
                };
                out.push(Storage {
                    object_id: id,
                    name,
                    total_bytes: values.GetUnsignedLargeIntegerValue(&WPD_STORAGE_CAPACITY).unwrap_or(0),
                    free_bytes: values
                        .GetUnsignedLargeIntegerValue(&WPD_STORAGE_FREE_SPACE_IN_BYTES)
                        .unwrap_or(0),
                });
            }
        }
        Ok(out)
    }
}

// ---- 読み書き ----

use windows::Win32::Devices::PortableDevices::{
    IPortableDeviceDataStream, IPortableDevicePropVariantCollection,
    PORTABLE_DEVICE_DELETE_WITH_RECURSION, PortableDevicePropVariantCollection,
    WPD_CONTENT_TYPE_FOLDER, WPD_CONTENT_TYPE_GENERIC_FILE, WPD_OBJECT_FORMAT,
    WPD_OBJECT_FORMAT_PROPERTIES_ONLY, WPD_OBJECT_FORMAT_UNSPECIFIED,
    WPD_OBJECT_ORIGINAL_FILE_NAME, WPD_OBJECT_PARENT_ID, WPD_OBJECT_SIZE, WPD_RESOURCE_DEFAULT,
};
use windows::Win32::System::Com::{IStream, STGC_DEFAULT, STGM_READ};
use windows::Win32::System::Com::CoTaskMemAlloc;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::core::Interface;

fn take_pwstr(p: PWSTR) -> String {
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s
}

impl Device {
    /// オブジェクトのファイル名（なければ表示名）。
    pub fn file_name(&self, object_id: &str) -> Result<String> {
        let wid = crate::wstr::to_wide(object_id);
        unsafe {
            let v = self.props.GetValues(PCWSTR(wid.as_ptr()), None)?;
            match v.GetStringValue(&WPD_OBJECT_ORIGINAL_FILE_NAME) {
                Ok(p) => Ok(take_pwstr(p)),
                Err(_) => Ok(take_pwstr(v.GetStringValue(&WPD_OBJECT_NAME)?)),
            }
        }
    }

    /// 親の直下から、名前が一致する子を探す（大文字小文字は区別しない）。
    pub fn find_child(&self, parent_id: &str, name: &str) -> Result<Option<String>> {
        for id in self.children(parent_id)? {
            if self.file_name(&id)?.eq_ignore_ascii_case(name) {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    /// フォルダを作る。すでにあればその ID を返す。
    pub fn ensure_folder(&self, parent_id: &str, name: &str) -> Result<String> {
        if let Some(id) = self.find_child(parent_id, name)? {
            return Ok(id);
        }
        let parent = crate::wstr::to_wide(parent_id);
        let wname = crate::wstr::to_wide(name);
        unsafe {
            let v: IPortableDeviceValues =
                CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER)?;
            v.SetStringValue(&WPD_OBJECT_PARENT_ID, PCWSTR(parent.as_ptr()))?;
            v.SetStringValue(&WPD_OBJECT_NAME, PCWSTR(wname.as_ptr()))?;
            v.SetStringValue(&WPD_OBJECT_ORIGINAL_FILE_NAME, PCWSTR(wname.as_ptr()))?;
            v.SetGuidValue(&WPD_OBJECT_CONTENT_TYPE, &WPD_CONTENT_TYPE_FOLDER)?;
            v.SetGuidValue(&WPD_OBJECT_FORMAT, &WPD_OBJECT_FORMAT_PROPERTIES_ONLY)?;
            let mut id = PWSTR::null();
            self.content.CreateObjectWithPropertiesOnly(&v, &mut id)?;
            Ok(take_pwstr(id))
        }
    }

    /// バイト列をファイルとして書き込み、できたオブジェクトの ID を返す。
    pub fn write_file(&self, parent_id: &str, name: &str, data: &[u8]) -> Result<String> {
        let parent = crate::wstr::to_wide(parent_id);
        let wname = crate::wstr::to_wide(name);
        unsafe {
            let v: IPortableDeviceValues =
                CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER)?;
            v.SetStringValue(&WPD_OBJECT_PARENT_ID, PCWSTR(parent.as_ptr()))?;
            v.SetStringValue(&WPD_OBJECT_NAME, PCWSTR(wname.as_ptr()))?;
            v.SetStringValue(&WPD_OBJECT_ORIGINAL_FILE_NAME, PCWSTR(wname.as_ptr()))?;
            v.SetUnsignedLargeIntegerValue(&WPD_OBJECT_SIZE, data.len() as u64)?;
            v.SetGuidValue(&WPD_OBJECT_CONTENT_TYPE, &WPD_CONTENT_TYPE_GENERIC_FILE)?;
            v.SetGuidValue(&WPD_OBJECT_FORMAT, &WPD_OBJECT_FORMAT_UNSPECIFIED)?;
            let mut stream: Option<IStream> = None;
            let mut chunk = 0u32;
            self.content.CreateObjectWithPropertiesAndData(
                &v,
                &mut stream,
                &mut chunk,
                std::ptr::null_mut(),
            )?;
            let stream = stream.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_POINTER))?;
            let chunk = (chunk as usize).max(64 * 1024);
            for part in data.chunks(chunk) {
                let mut written = 0u32;
                stream
                    .Write(part.as_ptr() as *const _, part.len() as u32, Some(&mut written))
                    .ok()?;
            }
            stream.Commit(STGC_DEFAULT)?;
            let ds: IPortableDeviceDataStream = stream.cast()?;
            Ok(take_pwstr(ds.GetObjectID()?))
        }
    }

    /// ファイルの中身を全部読む。
    pub fn read_file(&self, object_id: &str) -> Result<Vec<u8>> {
        let wid = crate::wstr::to_wide(object_id);
        unsafe {
            let res = self.content.Transfer()?;
            let mut chunk = 0u32;
            let mut stream: Option<IStream> = None;
            res.GetStream(
                PCWSTR(wid.as_ptr()),
                &WPD_RESOURCE_DEFAULT,
                STGM_READ.0,
                &mut chunk,
                &mut stream,
            )?;
            let stream = stream.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_POINTER))?;
            let mut buf = vec![0u8; (chunk as usize).max(64 * 1024)];
            let mut out = Vec::new();
            loop {
                let mut read = 0u32;
                let hr = stream.Read(buf.as_mut_ptr() as *mut _, buf.len() as u32, Some(&mut read));
                hr.ok()?;
                if read == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..read as usize]);
            }
            Ok(out)
        }
    }

    /// オブジェクトを消す。フォルダなら中身ごと消す。
    pub fn delete(&self, object_id: &str) -> Result<()> {
        unsafe {
            let ids: IPortableDevicePropVariantCollection =
                CoCreateInstance(&PortableDevicePropVariantCollection, None, CLSCTX_INPROC_SERVER)?;
            // 文字列の PROPVARIANT を作る。Microsoft の手本どおり、文字列は CoTaskMemAlloc で確保し、
            // Add のあと PropVariantClear で解放する（Add は中身をコピーする）。
            let w = crate::wstr::to_wide(object_id);
            let bytes = w.len() * std::mem::size_of::<u16>();
            let buf = CoTaskMemAlloc(bytes) as *mut u16;
            if buf.is_null() {
                return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_OUTOFMEMORY));
            }
            std::ptr::copy_nonoverlapping(w.as_ptr(), buf, w.len());
            let mut pv = PROPVARIANT::default();
            (*pv.Anonymous.Anonymous).vt = VT_LPWSTR;
            (*pv.Anonymous.Anonymous).Anonymous.pwszVal = PWSTR(buf);
            let added = ids.Add(&pv);
            let _ = PropVariantClear(&mut pv);
            added?;
            self.content.Delete(
                PORTABLE_DEVICE_DELETE_WITH_RECURSION.0 as u32,
                &ids,
                std::ptr::null_mut(),
            )?;
        }
        Ok(())
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        let _ = unsafe { self.device.Close() };
    }
}
