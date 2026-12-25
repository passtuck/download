use zeroize::Zeroizing;

#[cfg(windows)]
mod system {
    use std::mem::{size_of, zeroed};
    use std::ptr::null;
    use windows_sys::Win32::Foundation::{GlobalFree, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateFontW, DeleteDC, DeleteObject, DrawTextW, GetDeviceCaps, SelectObject, DT_NOPREFIX, DT_WORDBREAK, HDC, HORZRES, LOGPIXELSY,
        VERTRES,
    };
    use windows_sys::Win32::Storage::Xps::{EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        PrintDlgW, PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC, PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGW,
    };

    const POINTS: i32 = 12;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub fn page(dc: HDC, title: &str, text: &str, output: Option<&str>) -> bool {
        let (title, output) = (wide(title), output.map(wide));
        let mut text: Vec<u16> = text.encode_utf16().collect();
        let face = wide("Consolas");
        unsafe {
            let dpi = GetDeviceCaps(dc, LOGPIXELSY as i32);
            let doc = DOCINFOW {
                cbSize: size_of::<DOCINFOW>() as i32,
                lpszDocName: title.as_ptr(),
                lpszOutput: output.as_ref().map_or(null(), |o| o.as_ptr()),
                ..zeroed()
            };
            if StartDocW(dc, &doc) <= 0 {
                return false;
            }
            StartPage(dc);
            let font = CreateFontW(-POINTS * dpi / 72, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, face.as_ptr());
            let old = SelectObject(dc, font);
            let mut area = RECT {
                left: dpi * 3 / 4,
                top: dpi * 3 / 4,
                right: GetDeviceCaps(dc, HORZRES as i32) - dpi * 3 / 4,
                bottom: GetDeviceCaps(dc, VERTRES as i32) - dpi * 3 / 4,
            };
            DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut area, DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(dc, old);
            DeleteObject(font);
            EndPage(dc);
            zeroize::Zeroize::zeroize(&mut text);
            EndDoc(dc) > 0
        }
    }

    pub fn print(owner: isize, title: &str, text: &str) {
        unsafe {
            let mut ask = PRINTDLGW {
                lStructSize: size_of::<PRINTDLGW>() as u32,
                hwndOwner: owner as _,
                Flags: PD_RETURNDC | PD_NOPAGENUMS | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE,
                nCopies: 1,
                ..zeroed()
            };
            if PrintDlgW(&mut ask) != 0 && !ask.hDC.is_null() {
                page(ask.hDC, title, text, None);
                DeleteDC(ask.hDC);
            }
            for memory in [ask.hDevMode, ask.hDevNames] {
                if !memory.is_null() {
                    GlobalFree(memory);
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows_sys::Win32::Graphics::Gdi::CreateDCW;

        #[test]
        #[ignore = "needs the Microsoft Print to PDF printer"]
        fn prints_a_page_to_pdf() {
            let file = std::env::temp_dir().join("passtuck-print-test.pdf");
            let _ = std::fs::remove_file(&file);
            let dc = unsafe { CreateDCW(wide("WINSPOOL").as_ptr(), wide("Microsoft Print to PDF").as_ptr(), null(), null()) };
            assert!(!dc.is_null());
            assert!(page(dc, "Test", "Ключ\nSK-AAAA-BBBB\n", file.to_str()));
            unsafe { DeleteDC(dc) };
            for _ in 0..50 {
                if std::fs::metadata(&file).is_ok_and(|m| m.len() > 500) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            panic!("no page");
        }
    }
}

#[cfg(not(windows))]
mod system {
    use std::io::Write;
    use std::process::{Command, Stdio};

    pub fn print(_: isize, title: &str, text: &str) {
        let Ok(mut lp) = Command::new("lp").args(["-t", title, "-"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn() else { return };
        if let Some(mut input) = lp.stdin.take() {
            let _ = input.write_all(text.as_bytes());
        }
        let _ = lp.wait();
    }
}

pub fn print(owner: isize, title: String, text: Zeroizing<String>) {
    std::thread::spawn(move || system::print(owner, &title, &text));
}
