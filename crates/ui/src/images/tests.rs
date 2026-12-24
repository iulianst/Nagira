use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use nagira_core::settings;
use rune::Runtime;

use super::*;
use crate::edit_tests::typed;
use crate::mode::Mode;
use crate::tests::helpers::{click, config_folder, env, has_text, opened, settle};
use crate::{SETTINGS_FILE, set_mode, startup, view};

/// An image of `width` by `height` pixels.
fn svg(width: u32, height: u32) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\">\
         <rect width=\"{width}\" height=\"{height}\" fill=\"#c00\"/></svg>"
    )
}

/// A folder with `text` as its document, and images of 100 by 50 and 3000 by 1000 pixels. Returns the document.
fn folder(name: &str, text: &str) -> PathBuf {
    let folder = config_folder(&format!("images-{name}"));
    fs::create_dir_all(&folder).expect("a folder");
    fs::write(folder.join("a b.svg"), svg(100, 50)).expect("an image");
    fs::write(folder.join("wide.svg"), svg(3000, 1000)).expect("an image");
    let path = folder.join("doc.md");
    fs::write(&path, text).expect("a document");
    path
}

fn run(mut s: State) -> Runtime<State> {
    s.images.start(Arc::new(|| {}));
    let mut rt = Runtime::new(s, view, (900.0, 700.0), env());
    settle(&mut rt);
    rt
}

/// Lets the images that are asked for arrive.
fn wait(rt: &mut Runtime<State>) {
    let end = Instant::now() + Duration::from_secs(20);
    let is_loading = |s: &State| {
        let entries = s.images.entries.borrow();
        entries
            .values()
            .any(|entry| matches!(entry.picture, Picture::Loading))
    };
    settle(rt);
    while is_loading(&rt.state) {
        assert!(Instant::now() < end, "the images do not arrive");
        thread::sleep(Duration::from_millis(5));
        rt.update(|s, _| {
            s.images.take_arrived();
        });
        settle(rt);
    }
}

/// The places of the images that stand alone.
fn images(rt: &Runtime<State>) -> Vec<(String, [f32; 4])> {
    let elements = rt.elements().into_iter();
    let images = elements.filter(|e| e.role == "image");
    images
        .map(|e| (e.label.clone().unwrap_or_default(), e.rect))
        .collect()
}

/// Answers every request with an image, and counts them.
fn server() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("an address"));
    let count = Arc::new(AtomicUsize::new(0));
    let requests = count.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.expect("a request");
            requests.fetch_add(1, Ordering::SeqCst);
            let lines = BufReader::new(&stream).lines().map_while(Result::ok);
            lines.take_while(|line| !line.is_empty()).for_each(drop);
            let body = svg(80, 20);
            let length = body.len();
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close");
            // The client may be gone.
            let _ = stream.write_all(format!("{head}\r\n\r\n{body}").as_bytes());
        }
    });
    (address, count)
}

#[test]
fn an_image_alone_takes_its_own_size_up_to_the_page() {
    let path = folder(
        "alone",
        "![small](a%20b.svg)\n\n![wide](wide.svg)\n\n> ![in](wide.svg)\n",
    );
    let mut rt = run(opened(&path));
    assert!(has_text(&rt, "[image: small]"), "until it is there");
    wait(&mut rt);
    let found = images(&rt);
    let sizes: Vec<_> = found
        .iter()
        .map(|(label, [_, _, w, h])| (label.as_str(), w.round(), h.round()))
        .collect();
    // 900 points less the panel, the column of its button, the scroll bar and the page's padding.
    let page = 900.0 - 220.0 - 24.0 - 10.0 - 48.0;
    let third = |width: f32| (width / 3.0).round();
    let expected = [
        ("small", 100.0, 50.0),
        ("wide", page, third(page)),
        ("in", page - 20.0, third(page - 20.0)),
    ];
    assert_eq!(sizes, expected);
    // The rows make room for them.
    let tops: Vec<f32> = found.iter().map(|(_, rect)| rect[1]).collect();
    assert!(
        tops[1] >= tops[0] + 50.0 && tops[2] >= tops[1] + third(page),
        "{tops:?}"
    );
}

#[test]
fn an_image_grows_with_the_zoom() {
    let mut s = opened(&folder("zoom", "![a](a%20b.svg)\n"));
    s.font_steps = 4;
    let scale = s.font_scale();
    let mut rt = run(s);
    wait(&mut rt);
    let [_, _, width, _] = images(&rt)[0].1;
    assert!(
        scale > 1.0 && (width - 100.0 * scale).abs() < 0.01,
        "{width}"
    );
}

#[test]
fn an_image_in_a_line_makes_room_for_itself() {
    let text = "a ![b](a%20b.svg) c\n\nd\n\n| ![e](wide.svg) | f |\n|---|---|\n";
    let mut rt = run(opened(&folder("line", text)));
    let top = |rt: &Runtime<State>| crate::tests::helpers::text_rect(rt, "d")[1];
    let before = top(&rt);
    wait(&mut rt);
    assert!(top(&rt) > before + 25.0, "{} {before}", top(&rt));
    assert_eq!(images(&rt), [], "they are part of the text");
}

#[test]
fn what_cannot_be_shown_has_its_alt_text() {
    let text = "![gone](gone.png)\n\n![text](doc.md)\n\n![share](//server/a.png)\n\n![](data:,a)\n";
    let mut rt = run(opened(&folder("failed", text)));
    wait(&mut rt);
    for shown in [
        "[image: gone]",
        "[image: text]",
        "[image: share]",
        "[image]",
    ] {
        assert!(has_text(&rt, shown), "{shown}");
    }
    assert_eq!(images(&rt), []);
}

#[test]
fn the_web_is_asked_only_when_it_is_allowed() {
    let (address, count) = server();
    let config = config_folder("images-web-config");
    let path = folder(
        "web",
        &format!("![a]({address}/a.svg)\n\nb ![c]({address}/c.svg)\n"),
    );
    let mut rt = run(startup(Some(&path), Some(&config), None));
    wait(&mut rt);
    assert_eq!(count.load(Ordering::SeqCst), 0, "it is off at first");
    assert!(has_text(&rt, "[image: a]"));

    click(&mut rt, "settings-button");
    settle(&mut rt);
    click(&mut rt, "web-images-on");
    wait(&mut rt);
    assert_eq!(count.load(Ordering::SeqCst), 2);
    let sizes: Vec<_> = images(&rt).iter().map(|(_, r)| (r[2], r[3])).collect();
    assert_eq!(sizes, [(80.0, 20.0)]);
    let saved = || settings::load(&config.join(SETTINGS_FILE)).expect("the settings");
    assert!(saved().web_images);

    click(&mut rt, "web-images-off");
    wait(&mut rt);
    assert_eq!(images(&rt), [], "they go at once");
    assert_eq!(count.load(Ordering::SeqCst), 2);
    assert!(!saved().web_images);
    let _ = fs::remove_dir_all(&config);
}

#[test]
fn a_file_does_not_wait_for_a_server() {
    // It takes connections and says nothing.
    let silent = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = silent.local_addr().expect("an address");
    let web: Vec<String> = (0..8)
        .map(|i| format!("![w](http://{address}/{i})"))
        .collect();
    let web = web.join("\n\n");
    let mut s = opened(&folder("silent", &format!("![f](a%20b.svg)\n\n{web}")));
    s.settings.web_images = true;
    let mut rt = run(s);
    let end = Instant::now() + Duration::from_secs(8);
    while images(&rt).is_empty() {
        assert!(Instant::now() < end, "the file waits");
        thread::sleep(Duration::from_millis(5));
        rt.update(|s, _| {
            s.images.take_arrived();
        });
        settle(&mut rt);
    }
    assert_eq!(images(&rt)[0].0, "f");
}

/// The graphics card gets a large image after the first frame that has it, which leaves its place empty.
#[test]
fn the_page_is_drawn_again_when_the_cache_says_so() {
    let mut s = opened(&folder("again", "a\n"));
    s.images.start(Arc::new(|| {}));
    assert!(!s.images.take_arrived());
    let loader = s.images.loader.as_ref().expect("the loader");
    let image = loader.decode_now(svg(10, 10).into_bytes());
    assert!(image.is_ready());
    assert!(s.images.take_arrived());
    assert!(!s.images.take_arrived(), "once");
}

#[test]
fn a_phone_has_no_switch_for_the_web() {
    let mut rt = run(State::preview("a\n", None));
    click(&mut rt, "settings-button");
    settle(&mut rt);
    let has = |key: &str| rt.elements().iter().any(|e| e.key.as_deref() == Some(key));
    assert!(has("language-system") && !has("web-images-on"));
}

#[test]
fn edit_mode_shows_images_that_stand_alone() {
    let text = "a\n\n![b](a%20b.svg)\n![c](a%20b.svg)\n\n- ![d](a%20b.svg)\n\ne ![f](a%20b.svg)\n";
    let path = folder("edit", text);
    let mut rt = run(opened(&path));
    rt.update(|s, tx| set_mode(s, tx, Mode::Edit));
    settle(&mut rt);
    let rows = |rt: &Runtime<State>| {
        let elements = rt.elements().into_iter();
        let fields = elements.filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|key| key.starts_with("field-"))
        });
        fields.map(|e| e.rect[3]).collect::<Vec<f32>>()
    };
    let before = rows(&rt);
    wait(&mut rt);
    let after = rows(&rt);
    assert_eq!(before.len(), after.len());
    assert!(after[1] >= 50.0 && after[2] >= 50.0, "{after:?}");
    assert_eq!((before[0], before[3]), (after[0], after[3]));
    assert_eq!(images(&rt).len(), 1, "the one alone in the item");
    assert_eq!(fs::read_to_string(&path).expect("the file"), text);
}

#[test]
fn typing_goes_on_below_an_image_in_edit_mode() {
    let mut rt = run(opened(&folder("typing", "![b](a%20b.svg)\n")));
    rt.update(|s, tx| set_mode(s, tx, Mode::Edit));
    wait(&mut rt);
    let [x, y, w, h] = images(&rt)[0].1;
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    rt.key(typed("x"));
    settle(&mut rt);
    let doc = rt.state.doc.as_ref().expect("a document");
    assert!(
        doc.text().starts_with("![b](a%20b.svg)"),
        "{:?}",
        doc.text()
    );
    assert!(doc.text().contains('x'));
}

#[test]
fn another_document_lets_go_of_the_images() {
    let mut rt = run(opened(&folder("first", "![b](a%20b.svg)\n")));
    wait(&mut rt);
    let other = folder("second", "text\n");
    rt.drop_files(vec![other], Some((400.0, 300.0)));
    settle(&mut rt);
    assert!(rt.state.images.entries.borrow().is_empty());
}

#[test]
fn images_out_of_view_go_first_and_keep_their_room() {
    let mut rt = run(opened(&folder(
        "memory",
        "![a](a%20b.svg)\n\n![b](wide.svg)\n",
    )));
    wait(&mut rt);
    let s = &mut rt.state;
    s.images.trim(0);
    let is_ready = |s: &State| {
        let entries = s.images.entries.borrow();
        entries
            .values()
            .filter(|entry| matches!(entry.picture, Picture::Ready(_)))
            .count()
    };
    assert_eq!(is_ready(s), 2, "both are in view");
    s.images.revision += 5;
    s.image("wide.svg").expect("the image");
    s.images.trim(0);
    assert_eq!(is_ready(s), 1);
    let shown = s.image("a%20b.svg");
    assert!(
        matches!(shown, Some(Shown::Room([100.0, 50.0]))),
        "{shown:?}"
    );
}

/// Shows `svg` in a document. Returns its size in points, and how many of its pixels are painted.
fn shown(name: &str, svg: &str) -> ([f32; 2], usize) {
    let path = folder(name, "![a](text.svg)\n");
    fs::write(path.with_file_name("text.svg"), svg).expect("an image");
    let mut rt = run(opened(&path));
    wait(&mut rt);
    let Some(Shown::Picture(image, size)) = rt.state.image("text.svg") else {
        panic!("no image");
    };
    let (_, _, rgba) = image.pixels().to_rgba().expect("pixels");
    let painted = rgba.as_chunks::<4>().0.iter().filter(|pixel| pixel[3] > 0);
    (size, painted.count())
}

#[test]
fn an_svg_shows_its_text_at_its_own_size() {
    if rune::text::installed_families().is_empty() {
        return;
    }
    let svg = |width: u32, height: u32| {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\">\
             <text x=\"5\" y=\"30\" font-size=\"20\">Hello</text></svg>"
        )
    };
    let (size, painted) = shown("text", &svg(200, 40));
    assert_eq!(size, [200.0, 40.0]);
    assert!(painted > 100, "{painted}");
    // This one is drawn with fewer pixels than two for a point.
    assert_eq!(shown("tall-text", &svg(200, 5000)).0, [200.0, 5000.0]);
}
