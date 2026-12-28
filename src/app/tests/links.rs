//! Links to share: nothing is sent before there's a key and somebody asked for it.

use super::*;
use snap::share::{Accounts, Place, custom::Custom, storage::Storage, web::Answer};

const KEY: &str = "0123456789abcdef0123456789abcdef";

/// Somebody set up this place earlier.
fn at(place: Place, change: impl FnOnce(&mut Prefs)) -> Screen {
    let mut screen = screen(change);
    screen.window(Section::Link);
    let desk = screen.app.desk().unwrap();
    desk.place = place;
    desk.now = Accounts {
        imgbb: KEY.into(),
        imgur: "made0up".into(),
        storage: Storage { address: "https://made-up.example".into(), bucket: "shots".into(), key: "id".into(), secret: "secret".into(), public: "https://files.example".into(), ..Default::default() },
        custom: Custom { url: "https://up.example/new".into(), field: "file".into(), ..Default::default() },
        ..Default::default()
    };
    screen.app.use_place();
    assert_eq!(screen.app.prefs.link_to, Some(place));
    (screen.app.panel, screen.app.toast) = (None, None);
    screen.pc.take();
    screen
}

fn linked(change: impl FnOnce(&mut Prefs)) -> Screen {
    at(Place::ImgBb, change)
}

fn shot(screen: &mut Screen) {
    screen.shoot(Job::Screen);
    screen.until(|app| app.card.is_some());
}

fn posted(did: &[Did]) -> Vec<&str> {
    did.iter().filter_map(|did| if let Did::Sent(ask) = did { Some(ask.url.as_str()) } else { None }).collect()
}

/// Presses the link on the card.
fn press_link(screen: &mut Screen) {
    let taken = screen.app.card.as_ref().unwrap().taken.clone();
    screen.app.grant(card::Wish::Link, taken);
}

#[test]
fn nothing_is_sent_without_a_key() {
    let mut screen = screen(|prefs| prefs.flip(Task::Link));
    shot(&mut screen);
    press_link(&mut screen);
    screen.settle();
    assert!(posted(&screen.pc.take()).is_empty() && !screen.app.tasks().any(|task| task == Task::Link));
}

#[test]
fn with_a_key_nothing_is_sent_until_it_is_asked_for() {
    let mut screen = linked(|_| {});
    shot(&mut screen);
    screen.settle();
    assert!(posted(&screen.pc.take()).is_empty());
    press_link(&mut screen);
    screen.until(|app| app.shots.all[0].good_link(1_798_403_730).is_some());
    let did = screen.pc.take();
    assert_eq!(posted(&did), [format!("https://api.imgbb.com/1/upload?key={KEY}&expiration=2592000")]);
    assert!(did.contains(&Did::Words("https://i.example/lighthouse.png".into())) && screen.has("Saved, Link copied"), "{:?}", screen.words());
    // The second time it's only copied.
    press_link(&mut screen);
    screen.until(|app| app.toast.is_some());
    let did = screen.pc.take();
    assert!(posted(&did).is_empty() && did.contains(&Did::Words("https://i.example/lighthouse.png".into())));
}

#[test]
fn by_itself_it_leaves_the_picture_on_the_clipboard_unless_told_otherwise() {
    for first in [false, true] {
        let mut screen = linked(|prefs| {
            prefs.flip(Task::Link);
            prefs.link_first = first;
            prefs.link_days = 0;
        });
        shot(&mut screen);
        screen.until(|app| !app.shots.all[0].undo.is_empty());
        let did = screen.pc.take();
        assert_eq!(posted(&did), [format!("https://api.imgbb.com/1/upload?key={KEY}")]);
        assert_eq!(did.iter().any(|did| matches!(did, Did::Words(_))), first);
        assert!(did.contains(&Did::Copied(1280, 720)) && screen.app.shots.all[0].ends == 0);
        assert!(screen.has(if first { "Saved, Link copied" } else { "Copied, Saved, Link ready" }), "{:?}", screen.words());
    }
}

#[test]
fn asked_what_to_do_it_does_not_send_by_itself() {
    let mut screen = linked(|prefs| prefs.tasks = vec![Task::Draw, Task::Card]);
    shot_drawn(&mut screen);
    assert!(posted(&screen.pc.take()).is_empty() && screen.app.card.as_ref().is_some_and(Card::waits));
}

fn shot_drawn(screen: &mut Screen) {
    screen.shoot(Job::Screen);
    screen.until(|app| app.cover.as_ref().is_some_and(|cover| cover.taken.is_some()));
    screen.key(Key::Enter);
    screen.until(|app| app.card.is_some());
}

#[test]
fn what_goes_wrong_is_said_and_the_shot_is_still_there() {
    let mut screen = linked(|_| {});
    *screen.pc.web.lock().unwrap() = Box::new(|_| Err("No internet, so there’s no link".into()));
    shot(&mut screen);
    press_link(&mut screen);
    screen.until(|app| app.toast.is_some());
    assert!(screen.has("No internet, so there’s no link") && screen.app.shots.all[0].file.exists() && !screen.app.card.as_ref().unwrap().linking);
    *screen.pc.web.lock().unwrap() = Box::new(|_| Ok(Answer { status: 400, body: br#"{"error": {"message": "Invalid API v1 key."}}"#.to_vec(), ..Default::default() }));
    screen.app.toast = None;
    press_link(&mut screen);
    screen.until(|app| app.toast.is_some());
    assert!(screen.has("ImgBB doesn’t know that key"), "{:?}", screen.words());
}

#[test]
fn a_place_is_chosen_with_a_key_that_is_never_kept_as_it_is() {
    let mut screen = screen(|_| {});
    screen.window(Section::Link);
    assert!(!screen.has("Make a link for each shot") && !screen.has("Custom"));
    screen.press("Get a key");
    assert!(screen.pc.take().contains(&Did::Browsed("https://api.imgbb.com/".into())));
    screen.press("Use this");
    assert!(screen.has("Paste your key first") && !screen.app.linked());
    // What's copied goes where the cursor is, and nowhere else.
    screen.press("Paste it here");
    screen.frame(vec![E::Paste(KEY.into())]);
    screen.settle();
    assert!(screen.app.panel.as_ref().unwrap().search.is_empty() && !screen.words().iter().any(|words| words.contains(KEY)));
    screen.press("Use this");
    assert!(screen.app.prefs.link_to == Some(Place::ImgBb) && screen.has("Links are made with ImgBB"), "{:?}", screen.words());
    let kept = std::fs::read(screen.folder.join("places.key")).unwrap();
    assert!(!String::from_utf8_lossy(&kept).contains(KEY));
    assert!(posted(&screen.pc.take()).is_empty());
    screen.press("Make a link for each shot");
    assert!(screen.app.prefs.does(Task::Link));
    screen.press("Stop");
    assert!(!screen.app.linked() && !screen.app.prefs.does(Task::Link));
    screen.press("Forget");
    assert!(screen.has("Paste it here") && screen.app.desk().unwrap().kept == Accounts::default());
}

#[test]
fn escape_leaves_the_field_before_the_window() {
    let mut screen = screen(|_| {});
    screen.window(Section::Link);
    screen.press("Paste it here");
    screen.write("abc");
    assert_eq!(screen.app.desk().unwrap().now.imgbb, "abc");
    screen.key(Key::Escape);
    assert!(screen.app.panel.is_some());
    // Away from its page nothing of it is held.
    screen.press("Files");
    assert!(screen.app.panel.as_ref().unwrap().desk.is_none());
    screen.key(Key::Escape);
    assert!(screen.app.panel.is_none());
}

#[test]
fn each_place_makes_a_link_its_own_way() {
    for (place, to, link) in [
        (Place::Catbox, "https://litterbox.catbox.moe/", "https://files.catbox.moe/lighthouse.png"),
        (Place::Imgur, "https://api.imgur.com/3/image", "https://i.example/lighthouse.png"),
        (Place::Storage, "https://made-up.example/shots/", "https://files.example/"),
        (Place::Custom, "https://up.example/new", "https://files.example/lighthouse.png"),
    ] {
        let mut screen = at(place, |_| {});
        shot(&mut screen);
        press_link(&mut screen);
        screen.until(|app| !app.shots.all[0].link.is_empty());
        let did = screen.pc.take();
        assert!(posted(&did).len() == 1 && posted(&did)[0].starts_with(to), "{place:?} {did:?}");
        let shot = screen.app.shots.all[0].clone();
        assert!(shot.link.starts_with(link), "{}", shot.link);
        let name = shot.file.file_name().unwrap().to_string_lossy().into_owned();
        assert!(did.iter().all(|did| !matches!(did, Did::Sent(ask) if ask.url.contains(&name) || String::from_utf8_lossy(&ask.body).contains(&name))));
    }
}

#[test]
fn snap_takes_it_back_itself_where_it_can() {
    let mut screen = at(Place::Storage, |_| {});
    shot(&mut screen);
    press_link(&mut screen);
    screen.until(|app| !app.shots.all[0].undo.is_empty());
    let (file, link) = (screen.app.shots.all[0].file.clone(), screen.app.shots.all[0].link.clone());
    screen.pc.take();
    // A no leaves everything as it was.
    *screen.pc.web.lock().unwrap() = Box::new(|_| Ok(Answer { status: 403, ..Default::default() }));
    screen.app.take_offline(&file);
    screen.until(|app| app.toast.is_some());
    assert!(screen.app.shots.all[0].link == link && screen.has("It’s still online: that place said no (403)"), "{:?}", screen.words());
    *screen.pc.web.lock().unwrap() = Box::new(|_| Ok(Answer { status: 204, ..Default::default() }));
    screen.app.take_offline(&file);
    screen.until(|app| app.shots.all[0].link.is_empty());
    assert!(screen.pc.take().iter().any(|did| matches!(did, Did::Sent(ask) if ask.method == "DELETE")) && !screen.app.shots.all[0].is_online(1_798_403_730));
}

#[test]
fn a_test_sends_a_made_up_picture_and_cleans_up() {
    let mut screen = screen(|_| {});
    screen.window(Section::Link);
    screen.press("Catbox");
    screen.press("Test");
    screen.until(|app| app.toast.is_some());
    assert!(screen.has("It works. The test picture goes in an hour"), "{:?}", screen.words());
    let did = screen.pc.take();
    assert!(posted(&did).len() == 1 && posted(&did)[0].contains("litterbox") && !screen.app.linked());
    // One's own storage gets it, shows it, and loses it again.
    let mut screen = at(Place::Storage, |_| {});
    let kept: Mutex<Vec<u8>> = Mutex::default();
    *screen.pc.web.lock().unwrap() = Box::new(move |ask| {
        if ask.method == "PUT" {
            kept.lock().unwrap().clone_from(&ask.body);
        }
        Ok(Answer { status: 200, body: if ask.method == "GET" { kept.lock().unwrap().clone() } else { Vec::new() }, ..Default::default() })
    });
    screen.window(Section::Link);
    screen.press("Test");
    screen.until(|app| app.toast.is_some());
    assert!(screen.has("It works"), "{:?}", screen.words());
    let ways: Vec<String> = screen.pc.take().into_iter().filter_map(|did| if let Did::Sent(ask) = did { Some(ask.method) } else { None }).collect();
    assert_eq!(ways, ["PUT", "GET", "DELETE"]);
    // The file arrives, but the address for the links is wrong.
    *screen.pc.web.lock().unwrap() = Box::new(|ask| Ok(Answer { status: if ask.method == "GET" { 404 } else { 200 }, ..Default::default() }));
    screen.app.toast = None;
    screen.press("Test");
    screen.until(|app| app.toast.is_some());
    assert!(screen.has("It arrived, but its link doesn’t open. Check the address for the links"), "{:?}", screen.words());
}

#[test]
fn an_upload_file_is_only_filled_in_and_says_where_it_goes() {
    let mut screen = screen(|prefs| prefs.advanced = true);
    let file = screen.folder.join("mine.sxcu");
    std::fs::create_dir_all(&screen.folder).unwrap();
    std::fs::write(&file, r#"{"Version": "15.0.0", "Name": "Mine", "DestinationType": "ImageUploader", "RequestMethod": "POST", "RequestURL": "https://up.example/new", "Headers": {"X-Room": "4"}, "Body": "MultipartFormData", "FileFormName": "pic", "URL": "{json:link}"}"#).unwrap();
    *screen.pc.picked.lock().unwrap() = Some(file.clone());
    screen.window(Section::Link);
    screen.press("Custom");
    screen.press("Open a file");
    screen.until(|app| app.toast.is_some());
    assert!(screen.has("Goes to up.example") && screen.has("Also sends X-Room") && !screen.app.linked(), "{:?}", screen.words());
    assert!(posted(&screen.pc.take()).is_empty() && !screen.folder.join("places.key").exists());
    screen.press("Use this");
    assert_eq!(screen.app.prefs.link_to, Some(Place::Custom));
    // One that isn't one changes nothing.
    std::fs::write(&file, "MZ\0\0").unwrap();
    screen.app.toast = None;
    screen.press("Open a file");
    screen.until(|app| app.toast.is_some());
    assert!(screen.has("Goes to up.example"));
}

#[test]
fn a_picture_can_be_taken_offline_again() {
    let mut screen = linked(|_| {});
    shot(&mut screen);
    press_link(&mut screen);
    screen.until(|app| !app.shots.all[0].undo.is_empty());
    let file = screen.app.shots.all[0].file.clone();
    screen.app.take_offline(&file);
    assert!(screen.pc.take().contains(&Did::Browsed("https://example/lighthouse/away".into())));
    // Nobody gets that link any more, but the way to take it away stays until it ends.
    let shot = &screen.app.shots.all[0];
    assert!(shot.good_link(1_798_403_730).is_none() && shot.is_online(1_798_403_730) && !shot.is_online(1_798_403_730 + 31 * 86_400));
    screen.app.throw(&file);
    assert_eq!(screen.app.toast.as_ref().unwrap().words, "In the Recycle Bin, but its link still works");
}

#[test]
fn one_from_the_list_is_sent_once_and_a_video_not_at_all() {
    let mut screen = linked(|_| {});
    shot(&mut screen);
    screen.app.put_card_away();
    screen.window(Section::Shots);
    let shot = screen.app.shots.all[0].clone();
    screen.app.grant_shot(card::Wish::Link, &shot);
    screen.app.grant_shot(card::Wish::Link, &shot);
    screen.until(|app| !app.shots.all[0].undo.is_empty());
    assert_eq!(posted(&screen.pc.take()).len(), 1);
    assert!(screen.app.sending.is_empty());
    assert!(screen.app.takes(Some(Path::new("a.gif"))) && !screen.app.takes(Some(Path::new("a.mp4"))));
}
