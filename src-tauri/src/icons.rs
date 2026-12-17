use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::{LazyLock, Mutex};

use base64::Engine;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC,
    BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_USEFILEATTRIBUTES};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetClassLongPtrW, GetIconInfo, SendMessageTimeoutW, GCLP_HICON, GCLP_HICONSM,
    HICON, ICONINFO, ICON_BIG, ICON_SMALL, ICON_SMALL2, SMTO_ABORTIFHUNG, WM_GETICON,
};

static ICON_CACHE: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

pub fn get_icon_for_path(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let key = path.to_lowercase();
    if let Some(cached) = ICON_CACHE.lock().unwrap().get(&key) {
        return Some(cached.clone());
    }

    let wide = to_wide(path);
    let mut shfi = SHFILEINFOW::default();
    let flags = SHGFI_ICON | SHGFI_LARGEICON;
    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };

    let hicon = if res != 0 && !shfi.hIcon.is_invalid() {
        shfi.hIcon
    } else {
        // Fallback with USEFILEATTRIBUTES for virtual/missing paths
        let res2 = unsafe {
            SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                FILE_ATTRIBUTE_NORMAL,
                Some(&mut shfi),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                flags | SHGFI_USEFILEATTRIBUTES,
            )
        };
        if res2 != 0 && !shfi.hIcon.is_invalid() {
            shfi.hIcon
        } else {
            return None;
        }
    };

    let data_url = hicon_to_data_url(hicon);
    unsafe {
        let _ = DestroyIcon(hicon);
    }

    if let Some(ref url) = data_url {
        ICON_CACHE.lock().unwrap().insert(key, url.clone());
    }
    data_url
}

pub fn get_icon_for_hwnd(hwnd: HWND, fallback_path: &str) -> Option<String> {
    let cache_key = if !fallback_path.is_empty()
        && !fallback_path
            .to_lowercase()
            .ends_with("applicationframehost.exe")
    {
        Some(fallback_path.to_lowercase())
    } else {
        None
    };

    if let Some(ref key) = cache_key {
        if let Some(cached) = ICON_CACHE.lock().unwrap().get(key) {
            return Some(cached.clone());
        }
    }

    // Try querying the window itself for its icon
    let hicon = unsafe { query_hwnd_icon(hwnd) };
    if let Some(icon) = hicon {
        if let Some(url) = hicon_to_data_url(icon) {
            if let Some(key) = cache_key {
                ICON_CACHE.lock().unwrap().insert(key, url.clone());
            }
            return Some(url);
        }
    }

    if !fallback_path.is_empty() {
        return get_icon_for_path(fallback_path);
    }
    None
}

unsafe fn query_hwnd_icon(hwnd: HWND) -> Option<HICON> {
    let mut result: usize = 0;
    for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
        let lr = SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            WPARAM(kind as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            60,
            Some(&mut result),
        );
        if lr.0 != 0 && result != 0 {
            return Some(HICON(result as *mut std::ffi::c_void));
        }
    }

    let cls_big = GetClassLongPtrW(hwnd, GCLP_HICON);
    if cls_big != 0 {
        return Some(HICON(cls_big as *mut std::ffi::c_void));
    }
    let cls_sm = GetClassLongPtrW(hwnd, GCLP_HICONSM);
    if cls_sm != 0 {
        return Some(HICON(cls_sm as *mut std::ffi::c_void));
    }
    None
}

fn hicon_to_data_url(hicon: HICON) -> Option<String> {
    unsafe {
        let mut info = ICONINFO::default();
        if GetIconInfo(hicon, &mut info).is_err() {
            return None;
        }

        let result = extract_rgba_from_icon_info(&info);

        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor);
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask);
        }

        let (width, height, rgba) = result?;
        encode_rgba_to_png_data_url(width, height, &rgba)
    }
}

unsafe fn extract_rgba_from_icon_info(info: &ICONINFO) -> Option<(u32, u32, Vec<u8>)> {
    let hbm: HBITMAP = if !info.hbmColor.is_invalid() {
        info.hbmColor
    } else {
        info.hbmMask
    };
    if hbm.is_invalid() {
        return None;
    }

    let mut bmp = BITMAP::default();
    let got = GetObjectW(
        hbm,
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bmp as *mut BITMAP as *mut std::ffi::c_void),
    );
    if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
        return None;
    }

    let w = bmp.bmWidth as u32;
    let h = if info.hbmColor.is_invalid() {
        (bmp.bmHeight / 2).max(1) as u32
    } else {
        bmp.bmHeight as u32
    };

    let screen_dc = GetDC(HWND::default());
    let mem_dc = CreateCompatibleDC(screen_dc);

    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32), // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let pixel_count = (w as usize) * (h as usize);
    let mut bgra = vec![0u8; pixel_count * 4];
    let lines = GetDIBits(
        mem_dc,
        hbm,
        0,
        h,
        Some(bgra.as_mut_ptr() as *mut std::ffi::c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );

    if lines == 0 {
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(HWND::default(), screen_dc);
        return None;
    }

    // Check if alpha channel is completely zero (legacy non-alpha icon)
    let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
    let mut mask_bgra: Option<Vec<u8>> = None;

    if !has_alpha && !info.hbmMask.is_invalid() {
        let mut mask_buf = vec![0u8; pixel_count * 4];
        let m_lines = GetDIBits(
            mem_dc,
            info.hbmMask,
            0,
            h,
            Some(mask_buf.as_mut_ptr() as *mut std::ffi::c_void),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        if m_lines > 0 {
            mask_bgra = Some(mask_buf);
        }
    }

    let _ = DeleteDC(mem_dc);
    let _ = ReleaseDC(HWND::default(), screen_dc);

    let mut rgba = vec![0u8; pixel_count * 4];
    for i in 0..pixel_count {
        let o = i * 4;
        rgba[o] = bgra[o + 2]; // R
        rgba[o + 1] = bgra[o + 1]; // G
        rgba[o + 2] = bgra[o]; // B
        rgba[o + 3] = if has_alpha {
            bgra[o + 3]
        } else if let Some(ref mask) = mask_bgra {
            // In icon mask: 0 = opaque pixel, 255 = transparent pixel
            if mask[o] == 0 { 255 } else { 0 }
        } else {
            255
        };
    }

    Some((w, h, rgba))
}

fn encode_rgba_to_png_data_url(width: u32, height: u32, rgba: &[u8]) -> Option<String> {
    let mut buf = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut buf, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(buf);
    Some(format!("data:image/png;base64,{}", b64))
}
