use std::fs;
use std::io::Cursor;
use std::path::Path;
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HGDIOBJ, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
use windows_core::PCWSTR;

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode_base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            B64_TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Applies native Windows 11 rounded corners + immersive dark backdrop attribute to a frameless Tauri window.
pub fn style_native_window(win: &tauri::WebviewWindow) {
    let Ok(hwnd) = win.hwnd() else {
        return;
    };
    let dark: i32 = 1;
    let corner = DWMWCP_ROUND;
    // SAFETY: valid HWND obtained from Tauri WebviewWindow; DWM attributes ignore gracefully on Win10.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const dark).cast(),
            size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&raw const corner).cast(),
            size_of_val(&corner) as u32,
        );
    }
}

/// Extracts the Win32 executable icon as a `data:image/png;base64,...` URI cleanly.
pub fn extract_exe_icon_data_url(exe_path: &Path) -> Option<String> {
    if !exe_path.is_file() {
        return None;
    }
    let mut wide: Vec<u16> = exe_path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .collect();
    wide.push(0);

    let mut shfi = SHFILEINFOW::default();
    // SAFETY: valid null-terminated UTF-16 path passed to standard Win32 Shell icon query.
    let res = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res == 0 || shfi.hIcon.is_invalid() {
        return None;
    }

    let hicon = shfi.hIcon;
    let mut icon_info = ICONINFO::default();
    let ok_info = unsafe { GetIconInfo(hicon, &mut icon_info) }.is_ok();
    if !ok_info {
        unsafe {
            let _ = DestroyIcon(hicon);
        }
        return None;
    }

    let rgba_result = (|| -> Option<(u32, u32, Vec<u8>)> {
        if icon_info.hbmColor.is_invalid() {
            return None;
        }
        let mut bmp = BITMAP::default();
        let got = unsafe {
            GetObjectW(
                HGDIOBJ(icon_info.hbmColor.0),
                size_of::<BITMAP>() as i32,
                Some((&raw mut bmp).cast()),
            )
        };
        if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
            return None;
        }
        let w = bmp.bmWidth as u32;
        let h = bmp.bmHeight as u32;
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: bmp.bmWidth,
            biHeight: -bmp.bmHeight, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };

        let mut buf = vec![0u8; (w * h * 4) as usize];
        let hdc = unsafe { GetDC(None) };
        let scanlines = unsafe {
            GetDIBits(
                hdc,
                icon_info.hbmColor,
                0,
                h,
                Some(buf.as_mut_ptr().cast()),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };
        unsafe {
            let _ = ReleaseDC(None, hdc);
        }
        if scanlines == 0 {
            return None;
        }

        let mut has_alpha = false;
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2); // BGRA -> RGBA
            if px[3] != 0 {
                has_alpha = true;
            }
        }
        if !has_alpha {
            for px in buf.chunks_exact_mut(4) {
                px[3] = 0xFF;
            }
        }
        Some((w, h, buf))
    })();

    unsafe {
        if !icon_info.hbmColor.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(icon_info.hbmColor.0));
        }
        if !icon_info.hbmMask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
        }
        let _ = DestroyIcon(hicon);
    }

    let (w, h, rgba) = rgba_result?;
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(Cursor::new(&mut png_bytes), w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&rgba).ok()?;
    }

    Some(format!("data:image/png;base64,{}", encode_base64(&png_bytes)))
}

/// Copies a chosen local image safely into `%LOCALAPPDATA%\victory-launcher\covers\` and returns
/// its stored path. Rejects huge (> 12 MB) or unsupported files cleanly.
pub fn save_game_cover(home: &Path, game_id: &str, src: &Path) -> Result<String, String> {
    if !src.is_file() {
        return Err("La imagen de portada seleccionada no existe".into());
    }
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp"))
        .ok_or_else(|| "Formato no soportado (usa PNG, JPG o WEBP)".to_owned())?;

    let meta = fs::metadata(src).map_err(|e| format!("Error leyendo imagen: {e}"))?;
    if meta.len() > 12 * 1024 * 1024 {
        return Err("La portada supera el limite de 12 MB".into());
    }

    let covers_dir = home.join("covers");
    fs::create_dir_all(&covers_dir)
        .map_err(|e| format!("Error creando carpeta covers: {e}"))?;

    for old_ext in ["png", "jpg", "jpeg", "webp"] {
        let old = covers_dir.join(format!("{game_id}.{old_ext}"));
        if old.is_file() {
            let _ = fs::remove_file(old);
        }
    }

    let dest = covers_dir.join(format!("{game_id}.{ext}"));
    fs::copy(src, &dest).map_err(|e| format!("Error copiando portada: {e}"))?;
    Ok(dest.to_string_lossy().into_owned())
}

pub fn read_cover_data_url(cover_path: &str) -> Result<String, String> {
    let p = Path::new(cover_path);
    if !p.is_file() {
        return Err("Portada no encontrada".into());
    }
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_else(|| "png".into());
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        _ => "image/png",
    };
    let bytes = fs::read(p).map_err(|e| format!("Error leyendo portada: {e}"))?;
    Ok(format!("data:{mime};base64,{}", encode_base64(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_icon_from_system_executable() {
        let notepad = Path::new(r"C:\Windows\System32\notepad.exe");
        if notepad.is_file() {
            let uri = extract_exe_icon_data_url(notepad).unwrap();
            assert!(uri.starts_with("data:image/png;base64,"));
        }
    }
}
