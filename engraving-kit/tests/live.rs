//! Turns a made-up font on in the real system for a moment, so it is run by hand:
//! cargo test -p engraving-kit --test live -- --ignored

mod common;

use std::process::Command;
use std::time::{Duration, Instant};

use common::{SANS, font, place, put};
use engraving_kit::system::{Desk, Installed, Origin};
use engraving_kit::take::installed;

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
    let origin = installed(&desk, &[file.clone()].into()).into_iter().find(is_it).map(|f| f.origin);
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

/// On a Mac the other managers turn fonts on the way Engraving does.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "changes the real list of fonts for a moment"]
fn another_managers_font_is_found_taken_and_given_back() {
    use engraving_kit::{library::Library, take::read};
    let at = place("live-manager");
    let file = put(&at.join("theirs"), "theirs.ttf", &font("Engraving Manager Test", "Regular", SANS));
    let mut lib = Library::open(at.join("data"), Desk::default());
    lib.desk.turn_on(&file, "theirs").unwrap();
    let was: Vec<Installed> =
        installed(&lib.desk, &[].into()).into_iter().filter(|f| f.path == file).collect();
    assert_eq!(was.iter().map(|f| f.origin).collect::<Vec<_>>(), [Origin::Manager]);
    let entry = was[0].entry.clone();
    let out = lib.take(read(was).0, &at.join("home"), true, &at.join("jobs.json"));
    let on = lib.choices.on.values().next().map(|o| lib.desk.is_on(&o.entry, &o.file));
    let taken = (out.done, on, lib.desk.is_on(&entry, &file), file.is_file());
    let hash = lib.choices.taken[0].hash.clone();
    lib.put_back(&hash, &entry, &at.join("jobs.json")).unwrap();
    let back = lib.desk.is_on(&entry, &file);
    lib.desk.turn_off(&entry, &file).unwrap();
    assert_eq!((taken, back), ((1, Some(true), false, true), true));
}

/// A Mac and Linux turn a font on because it is in a folder, so this can only be seen there.
#[cfg(not(windows))]
#[test]
#[ignore = "puts a font among those of this user for a moment"]
fn a_font_of_this_user_is_taken_over_and_put_back() {
    use engraving_kit::{library::Library, take::read};
    let wait = |is_there: bool| {
        let start = Instant::now();
        // A Mac looks into the folder when it gets to it. Mostly that is 2 seconds, once it was over 30.
        while seen("Engraving Taken Test").0 != is_there && start.elapsed() < Duration::from_secs(120) {
            std::thread::sleep(Duration::from_millis(500));
        }
        println!("{is_there} after {:.1?}", start.elapsed());
        seen("Engraving Taken Test").0 == is_there
    };
    let at = place("live-take");
    let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap());
    let own = if cfg!(target_os = "macos") { "Library/Fonts" } else { ".local/share/fonts" };
    let old =
        put(&home.join(own), "engraving-taken-test.ttf", &font("Engraving Taken Test", "Regular", SANS));
    let mut lib = Library::open(at.join("data"), Desk::default());
    lib.desk.announce();
    let was_seen = wait(true);
    let was: Vec<Installed> = lib.desk.installed().into_iter().filter(|f| f.path == old).collect();
    assert_eq!(was.len(), 1);
    let entry = was[0].entry.clone();

    let out = lib.take(read(was).0, &at.join("home"), true, &at.join("jobs.json"));
    println!("{:?}", out.failed.iter().map(|f| &f.why).collect::<Vec<_>>());
    let is_taken = (out.done, old.exists(), wait(true));
    let hash = lib.choices.taken[0].hash.clone();
    lib.turn_off(std::slice::from_ref(&hash));
    lib.desk.announce();
    let is_off = wait(false);
    lib.put_back(&hash, &entry, &at.join("jobs.json")).unwrap();
    let is_back = (old.exists(), wait(true));
    // Out of the way again, whatever came of it.
    std::fs::rename(&old, at.join("done.ttf")).unwrap();
    lib.desk.announce();
    assert_eq!((was_seen, is_taken, is_off, is_back), (true, (1, false, true), true, (true, true)));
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
