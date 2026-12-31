//! What is behind the paperclip: the newest pictures of this computer, its folders, and other things to send.

use crate::chat::size_name;
use crate::sheet::Sheet;
use crate::style::*;
use crate::window::{TeleLink, day_name};
use crate::{files, wall};
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// Wide enough for four pictures in a row.
pub const WIDE: f32 = 580.;
const TILE: f32 = 137.;
const NEWEST: usize = 60;
/// As many as the official apps take at once.
const MOST: usize = 100;

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    path: PathBuf,
    folder: bool,
    size: u64,
    time: i64,
}

#[derive(Default)]
pub struct Shelf {
    /// The files are shown and not the gallery.
    files: bool,
    pictures: Option<Vec<Entry>>,
    small: HashMap<PathBuf, Arc<RenderImage>>,
    chosen: Vec<PathBuf>,
    /// The folder that is looked through, and what is in it.
    folder: Option<PathBuf>,
    inside: Vec<Entry>,
    recent: Vec<Entry>,
    /// Goes up with every opening, so slow answers for an older one are dropped.
    run: u32,
}

fn entry(path: PathBuf) -> Option<Entry> {
    let m = std::fs::metadata(&path).ok()?;
    let time = m.modified().unwrap_or(SystemTime::UNIX_EPOCH).duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64);
    Some(Entry { folder: m.is_dir(), size: m.len(), time, path })
}

fn name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}

/// Hidden, or only in the cloud: reading such a file would load it from there.
fn left_out(path: &Path) -> bool {
    if name(path).starts_with(['.', '$', '~']) {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Hidden, system, offline, and the two marks of files that a cloud only shows.
        const OUT: u32 = 0x2 | 0x4 | 0x1000 | 0x4_0000 | 0x40_0000;
        std::fs::symlink_metadata(path).is_ok_and(|m| m.file_attributes() & OUT != 0)
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        // Hidden, and the mark of files whose content is only in iCloud or another cloud.
        const OUT: u32 = 0x8000 | 0x4000_0000;
        std::fs::symlink_metadata(path).is_ok_and(|m| m.st_flags() & OUT != 0)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    false
}

fn read(folder: &Path) -> Vec<Entry> {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| !left_out(p)).filter_map(entry).collect()
}

/// The newest files below some folders that `want` accepts.
fn newest(places: &[PathBuf], deep: usize, most: usize, want: fn(&Path) -> bool) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut todo: Vec<(PathBuf, usize)> = places.iter().map(|p| (p.clone(), deep)).collect();
    // A folder may hold a whole program or a backup. So many are enough to find what is new.
    let mut looked = 0;
    while let Some((folder, deep)) = todo.pop().filter(|_| looked < 40_000) {
        for f in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            looked += 1;
            let path = f.path();
            let Ok(kind) = f.file_type() else { continue };
            // Links are not followed, they can lead in circles.
            if kind.is_dir() && deep > 0 && !left_out(&path) {
                todo.push((path, deep - 1));
            } else if kind.is_file() && want(&path) && !left_out(&path) {
                out.extend(entry(path));
            }
        }
    }
    out.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.path.cmp(&b.path)));
    out.dedup_by(|a, b| a.path == b.path);
    out.truncate(most);
    out
}

/// The user's own folders, with an icon each.
fn places() -> Vec<(&'static str, &'static str, PathBuf)> {
    // Tests have their own, so nobody's pictures end up in them.
    #[cfg(feature = "driver")]
    if std::env::var_os("TELELINK_HOME").is_some() {
        return vec![("Pictures", "image-fill", crate::store::folder().join("pictures"))];
    }
    [
        ("Downloads", "download-simple-fill", dirs::download_dir()),
        ("Desktop", "folder-fill", dirs::desktop_dir()),
        ("Documents", "file-fill", dirs::document_dir()),
        ("Pictures", "image-fill", dirs::picture_dir()),
        ("Videos", "video-camera-fill", dirs::video_dir()),
        ("Music", "music-note-fill", dirs::audio_dir()),
    ]
    .into_iter()
    .filter_map(|(name, icon, path)| Some((name, icon, path.filter(|p| p.is_dir())?)))
    .collect()
}

/// A small square of a picture, the right way up.
fn small(path: &Path) -> Option<Arc<RenderImage>> {
    use image::{DynamicImage, ImageDecoder, ImageReader, Limits, imageops::FilterType};
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let mut from = reader.into_decoder().ok()?;
    let way = from.orientation().ok();
    let mut p = DynamicImage::from_decoder(from).ok()?;
    if let Some(way) = way {
        p.apply_orientation(way);
    }
    Some(wall::picture(p.resize_to_fill(280, 280, FilterType::Triangle).into_rgba8()))
}

impl TeleLink {
    /// Looks for what is new on this computer, away from the window's own thread.
    pub fn open_shelf(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.x.shelf;
        s.run += 1;
        s.chosen.clear();
        (s.files, s.folder) = (false, None);
        let run = s.run;
        let known: Vec<PathBuf> = s.small.keys().cloned().collect();
        cx.spawn(async move |this, cx| {
            let work = cx.background_executor().clone();
            let all = work
                .spawn(async {
                    let of = |names: &[&str]| places().into_iter().filter(|p| names.contains(&p.0)).map(|p| p.2).collect::<Vec<_>>();
                    let pictures = newest(&of(&["Pictures", "Downloads", "Desktop", "Videos"]), 3, NEWEST, |p| files::is_photo(p) || files::is_film(p));
                    let recent = newest(&of(&["Downloads", "Documents", "Desktop"]), 0, 14, |_| true);
                    (pictures, recent)
                })
                .await;
            let wanted: Vec<PathBuf> = all.0.iter().map(|e| e.path.clone()).filter(|p| files::is_photo(p)).collect();
            let gone: Vec<PathBuf> = known.iter().filter(|p| !wanted.contains(p)).cloned().collect();
            let on = this.update(cx, |this, cx| {
                let s = &mut this.x.shelf;
                (s.pictures, s.recent) = (Some(all.0), all.1);
                let old: Vec<_> = gone.iter().filter_map(|p| s.small.remove(p)).collect();
                old.into_iter().for_each(|p| cx.drop_image(p, None));
                cx.notify();
            });
            if on.is_err() {
                return;
            }
            for some in wanted.into_iter().filter(|p| !known.contains(p)).collect::<Vec<_>>().chunks(4) {
                let work: Vec<_> = some.iter().cloned().map(|p| work.spawn(async move { small(&p).map(|s| (p, s)) })).collect();
                let mut made = Vec::new();
                for w in work {
                    made.extend(w.await);
                }
                let more = this.update(cx, |this, cx| {
                    this.x.shelf.small.extend(made);
                    cx.notify();
                    this.x.shelf.run == run && matches!(this.sheet, Some(Sheet::Attach))
                });
                if !matches!(more, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    fn open_folder(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        self.x.shelf.inside.clear();
        self.x.shelf.folder = folder.clone();
        if let Some(folder) = folder {
            cx.spawn(async move |this, cx| {
                let of = folder.clone();
                let mut all = cx.background_executor().spawn(async move { read(&of) }).await;
                all.sort_by_key(|e| (!e.folder, name(&e.path).to_lowercase()));
                all.truncate(400);
                let _ = this.update(cx, |this, cx| {
                    if this.x.shelf.folder.as_ref() == Some(&folder) {
                        this.x.shelf.inside = all;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn mark_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        let all = &mut self.x.shelf.chosen;
        match all.iter().position(|p| p == path) {
            Some(i) => drop(all.remove(i)),
            None if all.len() < MOST => all.push(path.to_owned()),
            None => {}
        }
        cx.notify();
    }

    fn take(&mut self, all: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        // What was chosen among the files goes out as it is.
        let whole = self.x.shelf.files;
        self.open_sheet(Sheet::Files(all), window, cx);
        self.flag = whole;
    }

    /// On to the last look at what was chosen, also with enter.
    pub fn shelf_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all = std::mem::take(&mut self.x.shelf.chosen);
        if !all.is_empty() {
            self.take(all, window, cx);
        }
    }

    /// The circle that chooses one of several.
    fn circle(&self, path: &Path, on_picture: bool, cx: &mut Context<Self>) -> Tap {
        let p = self.p;
        let number = self.x.shelf.chosen.iter().position(|c| c == path).map(|i| i + 1);
        let label = number.map_or_else(|| format!("Choose {}", name(path)), |n| format!("{}, chosen as number {n}", name(path)));
        let edge = if on_picture { white().into() } else { alpha(p.muted, 0.7) };
        let path = path.to_owned();
        self.tap(SharedString::from(format!("tick{}", path.display())), label)
            .size(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(px(24.))
                    .rounded_full()
                    .border_2()
                    .border_color(edge)
                    .bg(if number.is_some() { p.accent } else if on_picture { rgba(0x00000040) } else { rgba(0) })
                    .text_color(p.on_accent)
                    .text_size(px(12.))
                    .font_weight(FontWeight::BOLD)
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(number.map(|n| n.to_string())),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.mark_file(&path, cx);
            }))
    }

    /// A click opens it, unless some are chosen already. Then it is one more.
    fn picked_one(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.x.shelf.chosen.is_empty() { self.take(vec![path.to_owned()], window, cx) } else { self.mark_file(path, cx) }
    }

    pub fn shelf_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let p = self.p;
        if self.x.shelf.files {
            return self.file_rows(cx);
        }
        let Some(all) = self.x.shelf.pictures.clone() else {
            return vec![div().h(px(300.)).flex().items_center().justify_center().child(self.dots(p.accent)).into_any_element()];
        };
        let mut rows = vec![];
        if all.is_empty() {
            rows.push(self.title("No pictures yet"));
            rows.push(self.small("New photos and videos from your Pictures, Videos, Downloads and Desktop show up here."));
        }
        rows.push(
            div()
                .flex()
                .flex_wrap()
                .gap(px(4.))
                .rounded(px(18.))
                .overflow_hidden()
                .children(all.into_iter().map(|e| {
                    let on = self.x.shelf.chosen.contains(&e.path);
                    let film = files::is_film(&e.path);
                    let shown = self.x.shelf.small.get(&e.path).cloned();
                    let tick = self.circle(&e.path, true, cx);
                    let side = if on { TILE - 18. } else { TILE };
                    self.tap(SharedString::from(e.path.to_string_lossy().into_owned()), name(&e.path))
                        .relative()
                        .size(px(TILE))
                        .bg(alpha(p.accent, 0.12))
                        .flex()
                        .items_center()
                        .justify_center()
                        .map(|d| match shown {
                            Some(s) => d.child(img(s).size(px(side)).rounded(px(if on { 14. } else { 0. })).object_fit(ObjectFit::Cover)),
                            None => d.child(
                                div().p(px(10.)).flex().flex_col().items_center().gap(px(6.)).child(icon(if film { "play-fill" } else { "image-fill" }, p.accent, 28.)).when(film, |d| {
                                    d.child(div().max_w(px(TILE - 20.)).truncate().text_size(px(12.)).child(name(&e.path)))
                                }),
                            ),
                        })
                        .child(tick.absolute().top(px(2.)).right(px(2.)))
                        .on_click(cx.listener(move |this, _, window, cx| this.picked_one(&e.path, window, cx)))
                }))
                .into_any_element(),
        );
        rows.push(self.line("more-pictures", "folder", "Look for others", false).mt(px(6.)).on_click(cx.listener(|this, _, window, cx| {
            this.close_sheet(cx);
            this.choose_files(false, window, cx);
        })).into_any_element());
        rows
    }

    fn file_row(&self, picture: &str, text: String, about: String) -> Tap {
        let p = self.p;
        self.tap(SharedString::from(format!("{text}{about}")), text.clone())
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(10.))
            .py(px(7.))
            .rounded(px(18.))
            .hover(|s| s.bg(alpha(p.accent, 0.12)))
            .child(div().size(px(42.)).flex_none().rounded_full().bg(alpha(p.accent, 0.16)).flex().items_center().justify_center().child(icon(picture, p.accent, 21.)))
            .child(div().flex_1().min_w_0().child(div().truncate().font_weight(FontWeight::MEDIUM).child(text)).child(div().truncate().text_size(self.t(13.)).text_color(p.muted).child(about)))
    }

    fn entry_row(&self, e: Entry, cx: &mut Context<Self>) -> AnyElement {
        let path = e.path.clone();
        if e.folder {
            return self.file_row("folder-fill", name(&path), "Folder".into()).on_click(cx.listener(move |this, _, _, cx| this.open_folder(Some(path.clone()), cx))).into_any_element();
        }
        let picture = if files::is_photo(&path) { "image-fill" } else if files::is_film(&path) { "video-camera-fill" } else { "file-fill" };
        self.file_row(picture, name(&path), format!("{}, {}", size_name(e.size as i64), day_name(e.time)))
            .child(self.circle(&path, false, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.picked_one(&path, window, cx)))
            .into_any_element()
    }

    fn file_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if let Some(folder) = self.x.shelf.folder.clone() {
            // Not above the user's own folders; for that there is the system's window.
            let up = (!places().iter().any(|p| p.2 == folder)).then(|| folder.parent().map(Path::to_owned)).flatten();
            let mut rows = vec![self.line("folder-up", "caret-left", name(&folder), false).on_click(cx.listener(move |this, _, _, cx| this.open_folder(up.clone(), cx))).into_any_element()];
            let all = self.x.shelf.inside.clone();
            if all.is_empty() {
                rows.push(self.small("Nothing in here."));
            }
            rows.extend(all.into_iter().map(|e| self.entry_row(e, cx)));
            return rows;
        }
        let mut rows = vec![self.file_row("magnifying-glass", "Whole computer".into(), "Choose in the window of your system".into())
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_sheet(cx);
                this.choose_files(true, window, cx);
            }))
            .into_any_element()];
        rows.extend(places().into_iter().map(|(name, picture, path)| {
            self.file_row(picture, name.into(), "Look through this folder".into()).on_click(cx.listener(move |this, _, _, cx| this.open_folder(Some(path.clone()), cx))).into_any_element()
        }));
        let recent = self.x.shelf.recent.clone();
        if !recent.is_empty() {
            rows.push(div().px(px(12.)).pt(px(10.)).pb(px(4.)).text_size(self.t(14.)).font_weight(FontWeight::SEMIBOLD).text_color(self.p.muted).child("Recent files").into_any_element());
        }
        rows.extend(recent.into_iter().map(|e| self.entry_row(e, cx)));
        rows
    }

    /// Stays in sight below the gallery: how many are chosen, and the other ways to send something.
    pub fn shelf_foot(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.p;
        let tab = |id: &'static str, picture: &str, name: &'static str, on: bool| {
            let ink = if on { p.accent } else { p.text };
            self.tap(id, name)
                .w(px(74.))
                .py(px(7.))
                .rounded(px(20.))
                .when(on, |d| d.bg(alpha(p.accent, 0.16)))
                .when(!on, |d| d.hover(|s| s.bg(alpha(p.accent, 0.1))))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(3.))
                .text_size(self.snug(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ink)
                .child(icon(picture, ink, 21.))
                .child(name)
        };
        let show = |files: bool| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                let s = &mut this.x.shelf;
                (s.files, s.folder) = (files, None);
                s.chosen.clear();
                cx.notify();
            })
        };
        let to = |s: Sheet| cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| this.open_sheet(s.clone(), window, cx));
        let (files, n) = (self.x.shelf.files, self.x.shelf.chosen.len());
        div()
            .flex_none()
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .when(n > 0, |d| {
                d.child(self.pill("shelf-next", if n == 1 { "Next, 1 chosen".into() } else { format!("Next, {n} chosen") }).on_click(cx.listener(|this, _, window, cx| this.shelf_next(window, cx))))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(2.))
                    .child(tab("send-photo", "image-fill", "Gallery", !files).on_click(show(false)))
                    .child(tab("send-file", "file-fill", "File", files).on_click(show(true)))
                    .child(tab("send-place", "map-pin-fill", "Location", false).on_click(to(Sheet::Place)))
                    .child(tab("send-contact", "user", "Contact", false).on_click(to(Sheet::Contact)))
                    .child(tab("send-poll", "chart-bar-horizontal", "Poll", false).on_click(to(Sheet::Poll)))
                    .child(tab("send-music", "music-note-fill", "Music", false).on_click(cx.listener(|this, _, window, cx| {
                        this.close_sheet(cx);
                        this.choose_files(false, window, cx);
                    })))
                    .child(tab("send-quick", "lightning-fill", "Quick reply", false).on_click(to(Sheet::Quick))),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{SystemTime, files, name, newest, read, small};

    #[test]
    fn finds_the_newest_pictures_and_makes_them_small() {
        let root = std::env::temp_dir().join(format!("telelink-shelf-{}", std::process::id()));
        let deep = root.join("a/b");
        std::fs::create_dir_all(&deep).unwrap();
        for (i, at) in [root.join("old.png"), deep.join("new.png"), root.join(".hidden.png"), root.join("text.txt")].iter().enumerate() {
            image::RgbImage::from_pixel(40, 20, image::Rgb([9, 9, 9])).save_with_format(at, image::ImageFormat::Png).unwrap();
            let time = SystemTime::now() - std::time::Duration::from_secs(1000 - i as u64 * 100);
            std::fs::File::options().write(true).open(at).unwrap().set_modified(time).unwrap();
        }
        let names = |deep| newest(std::slice::from_ref(&root), deep, 9, files::is_photo).iter().map(|e| name(&e.path)).collect::<Vec<_>>();
        assert_eq!(names(3), ["new.png", "old.png"]);
        assert_eq!(names(0), ["old.png"]);
        assert_eq!(read(&root).len(), 3);
        assert_eq!(small(&root.join("old.png")).unwrap().size(0).width.0, 280);
        assert!(small(&root.join("none.png")).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
}
