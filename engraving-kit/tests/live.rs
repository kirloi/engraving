//! Turns a made-up font on in the real system for a moment, so it is run by hand:
//! cargo test -p engraving-kit --test live -- --ignored

mod common;

use std::process::Command;
use std::time::{Duration, Instant};

use common::{SANS, font, place, put};
use engraving_kit::system::{Desk, Installed, Origin};

/// Whether a program that opens now finds the font, twice: a Mac and Linux have one way to ask.
#[cfg(not(windows))]
fn seen(family: &str) -> (bool, bool) {
    let run = |program: &str, args: &[&str]| {
        let out = Command::new(program).args(args).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let is_there = if cfg!(target_os = "macos") {
        let ask = format!(
            "ObjC.import('AppKit'); $.NSFontManager.sharedFontManager.availableFontFamilies.containsObject('{family}')"
        );
        run("osascript", &["-l", "JavaScript", "-e", &ask]) == "true"
    } else {
        !run("fc-list", &[&format!(":family={family}")]).is_empty()
    };
    (is_there, is_there)
}

/// Whether GDI, asked directly, and a program that opens now and asks DirectWrite find the font.
/// Not GDI+: it answers from a list of its own that is hours behind.
#[cfg(windows)]
fn seen(family: &str) -> (bool, bool) {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::LPARAM;
    use windows_sys::Win32::Graphics::Gdi::*;
    unsafe extern "system" fn count(_: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, found: LPARAM) -> i32 {
        // SAFETY: the address of `found` below, which outlives the call.
        unsafe { *(found as *mut u32) += 1 };
        1
    }
    let mut found = 0u32;
    // SAFETY: zeros are a font of any kind; its name is shorter than its room.
    unsafe {
        let mut like: LOGFONTW = std::mem::zeroed();
        like.lfCharSet = DEFAULT_CHARSET;
        family.encode_utf16().zip(&mut like.lfFaceName).for_each(|(c, to)| *to = c);
        let screen = GetDC(null_mut());
        EnumFontFamiliesExW(screen, &like, Some(count), &raw mut found as LPARAM, 0);
        ReleaseDC(null_mut(), screen);
    }
    let ask = format!(
        "Add-Type -AssemblyName PresentationCore; [Windows.Media.Fonts]::SystemFontFamilies.Source -contains '{family}'"
    );
    let out = Command::new("powershell").args(["-NoProfile", "-Command", &ask]).output().unwrap();
    (found > 0, String::from_utf8_lossy(&out.stdout).trim() == "True")
}

#[test]
#[ignore = "changes the real list of fonts for a moment"]
fn apps_see_a_font_only_while_it_is_on() {
    let at = place("live");
    let file = put(&at, "live.ttf", &font("Engraving Live Test", "Regular", SANS));
    let desk = Desk::default();
    let entry = desk.turn_on(&file, "Engraving Live Test Regular").unwrap();
    desk.announce();
    let (is_on, while_on) = (desk.is_on(&entry, &file), seen("Engraving Live Test"));
    // Linux lists the link, by the name it was given.
    let is_it = |f: &Installed| f.path == file || f.entry == entry;
    let origin = desk.installed().into_iter().find(is_it).map(|f| f.origin);
    desk.turn_off(&entry, &file).unwrap();
    desk.announce();
    // GDI knows at once. DirectWrite hears it from a service of Windows, which takes a moment.
    let start = Instant::now();
    let mut after = seen("Engraving Live Test");
    assert!(!after.0);
    while after.1 && start.elapsed() < Duration::from_secs(20) {
        after = seen("Engraving Live Test");
    }
    println!("DirectWrite let go after {:.1?}", start.elapsed());
    assert_eq!((is_on, while_on), (true, (true, true)));
    assert_eq!(origin, Some(Origin::Ours));
    assert_eq!((desk.is_on(&entry, &file), after), (false, (false, false)));
}

/// Only looks. Nothing is changed.
#[test]
#[ignore = "depends on the fonts of this computer"]
fn what_is_installed_here() {
    let all = Desk::default().installed();
    for origin in [Origin::Ours, Origin::Manager, Origin::User, Origin::Everyone, Origin::System] {
        let of: Vec<_> = all.iter().filter(|f| f.origin == origin).collect();
        println!(
            "{origin:?}: {} {:?} {:?}",
            of.len(),
            of.first().map(|f| &f.path),
            of.first().map(|f| &f.who)
        );
    }
    assert!(all.iter().any(|f| f.origin == Origin::System));
}
