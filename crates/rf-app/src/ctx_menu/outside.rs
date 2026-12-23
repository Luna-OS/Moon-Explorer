//! Moon Explorer's menu outside Moon Explorer (Settings › Context menu › "Moon menu in File Explorer and on the desktop"):
//! `rf_win::outside_menu` takes the right click, and here the menu is made and shown where it was. What the menu does is done by
//! Explorer's own view where it can be (cut, delete, rename, sort), so its list stays right, and by our own code where that is the
//! point of it (compress, extract, convert, tags, the terminal).
//!
//! The menu needs a window of ours to belong to: a small one that is never shown, made for each click and gone with the menu.

use std::cell::Cell;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use rf_win::outside_menu::{Clicked, Layout, SortBy, View, click_for_windows};

use super::*;
use crate::fluent_menu::Outside;

/// A click with what the reading thread found out about it (nothing of this is asked on the interface thread).
struct Seen {
    click: Clicked,
    facts: HeaderFacts,
    picture: Option<rf_win::thumbs::Bgra>,
    /// One folder is clicked.
    single_dir: bool,
    can_paste: bool,
}

static CLICKS: OnceLock<UnboundedSender<Seen>> = OnceLock::new();
/// The setting as it was last given to [`sync`].
static WANTED: AtomicBool = AtomicBool::new(false);

/// Starts taking clicks while the setting is `on` (once, for the file manager's own process: see `activate_main_services`).
pub fn listen(on: bool, cx: &mut App) {
    let (tx, mut rx) = unbounded::<Seen>();
    if CLICKS.set(tx).is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        while let Some(seen) = rx.next().await {
            let at = seen.click.at;
            if !cx.update(|cx| open(seen, cx)) {
                click_for_windows(at);
            }
        }
    })
    .detach();
    sync(on);
}

/// The setting changed.
pub fn sync(on: bool) {
    let Some(tx) = CLICKS.get() else { return };
    WANTED.store(on, Ordering::Relaxed);
    // (off the interface thread: turning the hook off waits for its thread; two quick changes end with the last one)
    std::thread::spawn(move || {
        rf_win::outside_menu::set(WANTED.load(Ordering::Relaxed), move |click| tx.unbounded_send(look_at(click)).is_ok());
    });
}

/// Runs on the reading thread.
fn look_at(click: Clicked) -> Seen {
    let about = click.items.first().unwrap_or(&click.folder).clone();
    let meta = |p: &Path| std::fs::metadata(p).ok();
    let mut single_dir = false;
    let facts = match click.items.as_slice() {
        [] => HeaderFacts::Folder { title: rf_core::history::display_name(&click.folder), items: None },
        [one] => {
            let m = meta(one);
            single_dir = m.as_ref().is_some_and(|m| m.is_dir());
            let ext = one.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            HeaderFacts::One {
                title: rf_core::history::display_name(one),
                kind: crate::icons::type_label_of(single_dir, &ext),
                size: m.filter(|m| !m.is_dir()).map(|m| m.len()),
            }
        }
        // (a large selection is not asked file by file while the menu waits)
        many => {
            let size = if many.len() <= 64 { many.iter().map(|p| meta(p).filter(|m| !m.is_dir()).map(|m| m.len())).sum() } else { None };
            HeaderFacts::Many { count: many.len(), size }
        }
    };
    let picture = rf_win::thumbs::get_image(&about, 48, rf_win::thumbs::Kind::Icon).ok();
    Seen { facts, picture, single_dir, can_paste: rf_win::clipboard::can_paste(), click }
}

/// Runs a call into Explorer's view off the interface thread.
fn on_view(view: View, what: &'static str, f: impl Fn(View) -> anyhow::Result<()> + Send + Sync + Clone + 'static) -> impl Fn(&mut Window, &mut App) + 'static {
    move |_, _| {
        let f = f.clone();
        std::thread::spawn(move || {
            if let Err(e) = f(view) {
                log::warn!("outside menu, {what}: {e:#}");
            }
        });
    }
}

fn verb(view: View, verb: &'static str) -> impl Fn(&mut Window, &mut App) + 'static {
    on_view(view, verb, move |v| v.verb(Some(verb)))
}

/// Cut or copy: Explorer's own, which also greys what is cut; when nothing arrives on the clipboard, ours.
fn to_clipboard(view: View, items: Vec<PathBuf>, kind: Transfer) -> impl Fn(&mut Window, &mut App) + 'static {
    let name = if matches!(kind, Transfer::Move) { "cut" } else { "copy" };
    on_view(view, name, move |v| {
        let before = rf_win::clipboard::sequence();
        let said = v.verb(Some(name));
        for _ in 0..8 {
            if rf_win::clipboard::sequence() != before {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        log::info!("outside menu, {name}: Explorer put nothing on the clipboard ({said:?})");
        let items = items.clone();
        rf_win::sta::run_clipboard(move |owner| {
            if let Err(e) = rf_win::clipboard::set_files(owner, &items, kind) {
                log::warn!("outside menu, {name}: {e:#}");
            }
        });
        Ok(())
    })
}

/// Runs a verb of the shell on `target` (not through Explorer's view).
fn shell_verb(target: ShellTarget, verb: &'static str) -> impl Fn(&mut Window, &mut App) + 'static {
    move |_, _| {
        let target = target.clone();
        rf_win::sta::run(move |owner| {
            if let Err(e) = rf_win::ctxmenu::invoke_verb(owner, &target, verb, cursor()) {
                log::warn!("outside menu, {verb}: {e:#}");
            }
        });
    }
}

/// Opens the menu for a click; false when it could not be opened (the click goes back to Windows).
fn open(seen: Seen, cx: &mut App) -> bool {
    let Seen { click, facts, picture, single_dir, can_paste } = seen;
    let ((x, y), work) = rf_win::look::win::logical_point(click.at);
    let display_id = cx
        .displays()
        .into_iter()
        .find(|d| {
            let b = d.visible_bounds();
            (f32::from(b.origin.x) - work[0]).abs() < 2.0 && (f32::from(b.origin.y) - work[1]).abs() < 2.0
        })
        .map(|d| d.id());
    let options = WindowOptions {
        display_id,
        window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(x), px(y)), size: size(px(1.), px(1.)) })),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    let carrier: AnyWindowHandle = match cx.open_window_sync(options, |_, cx| cx.new(|_| Empty)) {
        Ok(w) => w.into(),
        Err(e) => {
            log::warn!("outside menu: {e:#}");
            return false;
        }
    };
    fluent_menu::note_outside_window(carrier.window_id());
    // Windows' share sheet belongs to the window it is asked over: the carrier stays for it
    let sharing = Rc::new(Cell::new(false));
    let view = click.view;
    let background = click.items.is_empty();
    let me = Me::new_invalid();
    let mut menu = if background { background_rows(&click, can_paste, cx) } else { item_rows(&click, single_dir, can_paste, &sharing, cx) };
    own_access_keys(&mut menu.items);
    let picture = picture.as_ref().and_then(crate::image_cache::to_render_image);
    let header = menu_header_of(facts, picture, background || single_dir, click.items.first().map(|p| p.as_path()));
    let outside = Outside {
        opened: std::time::Instant::now(),
        give_back: Rc::new(move |cx| cx.background_spawn(async move { view.focus() }).detach()),
        done: Rc::new(move |cx| {
            let wait = sharing.get().then_some(Duration::from_secs(180));
            cx.spawn(async move |cx| {
                if let Some(wait) = wait {
                    cx.background_executor().timer(wait).await;
                }
                let _ = carrier.update(cx, |_, window, _| window.remove_window());
            })
            .detach();
        }),
    };
    let target = if background { ShellTarget::Background(click.folder.clone()) } else { ShellTarget::Items(click.items.clone()) };
    let pkg_items = if background { vec![click.folder.clone()] } else { click.items.clone() };
    let job = start_menu_job(target, pkg_items, background);
    let shown = carrier.update(cx, |_, window, cx| fluent_menu::show_outside(menu, header, "more", outside, window, cx)).ok().flatten();
    let Some(menu) = shown else {
        let _ = carrier.update(cx, |_, window, _| window.remove_window());
        return false;
    };
    fill(menu.downgrade(), me, click, job, cx);
    true
}

fn more_row() -> Item {
    Item::Sub { hint: None, mnemonic: None, label: t!("Diğer seçenekleri göster").into(), icon: icon(L::Ellipsis), items: Sub::Pending { key: "more", fallback: None }, click: None }
}

fn terminal_row(dir: &Path) -> Item {
    let d = dir.to_path_buf();
    with_admin_terminal(Item::action(t!("Terminalde aç"), icon(L::SquareTerminal), move |_, _| open_terminal(d.clone())), dir)
}

fn in_moon_explorer(args: Vec<String>) -> Item {
    Item::action(t!("Moon Explorer'ta aç"), icon(L::Moon), move |_, _| crate::dock::actions::run_moon_explorer(args.clone()))
}

fn item_rows(click: &Clicked, single_dir: bool, can_paste: bool, sharing: &Rc<Cell<bool>>, cx: &mut App) -> Menu {
    let (view, items) = (click.view, &click.items);
    let mp = cx.global::<crate::settings::Settings>().menu.clone();
    let single = items.len() == 1;
    let one = items[0].clone();

    let (share_items, share_flag) = (items.clone(), sharing.clone());
    let mut quick = vec![
        Quick::new(L::Scissors, t!("Kes  (Ctrl+X)"), true, to_clipboard(view, items.clone(), Transfer::Move)).key('t'),
        Quick::new(L::Copy, t!("Kopyala  (Ctrl+C)"), true, to_clipboard(view, items.clone(), Transfer::Copy)).key('c'),
        Quick::new(L::TextCursorInput, t!("Yeniden adlandır  (F2)"), true, on_view(view, "rename", |v| v.rename())).key('m'),
        Quick::new(L::Share2, t!("Paylaş"), !single_dir, move |window, cx| {
            share_flag.set(true);
            let hwnd = crate::look::window::hwnd_of(window);
            rf_win::window::bring_to_front_quietly(hwnd);
            crate::share::open(hwnd, share_items.clone(), cx);
        }),
        Quick::new(L::Trash, t!("Sil  (Del)"), true, verb(view, "delete")).key('d'),
        Quick::new(L::Wrench, t!("Özellikler  (Alt+Enter)"), true, verb(view, "properties")).key('r'),
    ];
    if single_dir {
        quick.insert(2, Quick::new(L::ClipboardPaste, t!("Yapıştır  (Ctrl+V)"), can_paste, shell_verb(ShellTarget::Background(one.clone()), "paste")).key('p'));
    }

    let mut open = Item::action(t!("Aç"), icon(L::SquareArrowOutUpRight), on_view(view, "open", |v| v.verb(None))).hint("Enter");
    if single && rf_win::fileactions::is_runnable(&one) {
        open = open.side(L::ShieldCheck, t!("Yönetici olarak çalıştır"), true, shell_verb(ShellTarget::One(one.clone()), "runas"));
    }
    let mut v = vec![open];
    if !single_dir {
        v.push(Item::Sub { hint: None, mnemonic: None, label: t!("Şununla aç").into(), icon: icon(L::LayoutGrid), items: Sub::Pending { key: "openwith", fallback: None }, click: None });
    }
    v.push(in_moon_explorer(if single_dir { vec![one.display().to_string()] } else { vec!["--select".into(), one.display().to_string()] }));
    if mp.compress && items.iter().all(|p| rf_archive::is_supported(p)) {
        v.push(Item::sub(t!("Çıkar"), icon(L::FolderOutput), extract_menu(items)));
    }
    v.push(Item::Separator);
    if mp.compress {
        // (the first row opens a dialog in a window of ours, and there is none here)
        let rows: Vec<Item> = compress_menu(items).into_iter().skip(2).collect();
        let quick_items = items.clone();
        v.push(match quick_compress_format(cx.global::<crate::settings::Settings>().quick_compress) {
            Some(f) => Item::sub_click(t!("Sıkıştır"), icon(L::Archive), rows, move |_, cx| quick_compress(cx, quick_items.clone(), f)),
            None => Item::sub(t!("Sıkıştır"), icon(L::Archive), rows),
        });
    }
    if mp.convert {
        // (pictures only, without the hint for the settings dialog at the end, which needs a window of ours)
        let targets = convert_targets(items);
        if !targets.is_empty() {
            let mut rows = convert_menu(items, &targets);
            rows.truncate(rows.len().saturating_sub(2));
            v.push(Item::sub(t!("Dönüştür"), icon(L::Replace), rows));
        }
    }
    if mp.copy_path {
        let paths = items.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\r\n");
        v.push(Item::action(t!("Öğe yolunu kopyala"), icon(L::ClipboardCopy), move |_, cx| cx.write_to_clipboard(ClipboardItem::new_string(paths.clone()))).hint("Ctrl+Shift+C"));
    }
    if mp.tags {
        v.push(Item::sub(t!("Etiketler"), icon(L::Tag), tag_items(&Me::new_invalid(), items, cx)));
    }
    if single {
        v.push(Item::action(t!("Sık kullanılanlara ekle"), icon(L::Star), verb(view, if single_dir { "pintohome" } else { "pintohomefile" })));
        if single_dir || rf_win::fileactions::is_runnable(&one) || one.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            v.push(Item::action(t!("Başlat'a sabitle"), icon(L::Pin), verb(view, "pintostartscreen")));
        }
    }
    if single_dir && mp.terminal && can_open_terminal(&one) {
        v.push(Item::Separator);
        v.push(terminal_row(&one));
    }
    v.push(Item::Separator);
    v.push(more_row());
    Menu { quick, items: v }
}

fn background_rows(click: &Clicked, can_paste: bool, cx: &mut App) -> Menu {
    let (view, folder) = (click.view, &click.folder);
    let mp = cx.global::<crate::settings::Settings>().menu.clone();
    let layout = |label: &str, ic: L, l: Layout| Item::action(label.to_string(), icon(ic), on_view(view, "view", move |v| v.set_layout(l)));
    let mut layouts = vec![
        layout(t!("Büyük simgeler"), L::Grid2x2, Layout::LargeIcons),
        layout(t!("Orta boyutlu simgeler"), L::LayoutGrid, Layout::MediumIcons),
        layout(t!("Küçük simgeler"), L::Grid3x3, Layout::SmallIcons),
    ];
    // (the desktop shows icons only)
    if !view.desktop {
        layouts.extend([layout(t!("Liste"), L::List, Layout::List), layout(t!("Ayrıntılar"), L::Rows3, Layout::Details), layout(t!("Kartlar"), L::LayoutList, Layout::Tiles)]);
    }
    let sort = |label: &str, by: SortBy| Item::action(label.to_string(), MenuIcon::None, on_view(view, "sort", move |v| v.sort_by(by)));
    let sorts = vec![sort(t!("Ad"), SortBy::Name), sort(t!("Değiştirme tarihi"), SortBy::Modified), sort(t!("Tür"), SortBy::Type), sort(t!("Boyut"), SortBy::Size)];
    let mut v = vec![
        Item::sub(t!("Sayfa düzeni"), icon(L::LayoutGrid), layouts),
        Item::sub(t!("Sırala"), icon(L::ArrowUpDown), sorts),
        Item::action(t!("Yenile"), icon(L::RotateCw), on_view(view, "refresh", |v| v.refresh())).hint("F5"),
        Item::Separator,
        Item::Sub { hint: None, mnemonic: None, label: t!("Yeni").into(), icon: icon(L::CirclePlus), items: Sub::Pending { key: "new", fallback: None }, click: None },
        in_moon_explorer(vec![folder.display().to_string()]),
    ];
    if mp.terminal && can_open_terminal(folder) {
        v.push(terminal_row(folder));
    }
    if view.desktop {
        let page = |uri: &'static str| {
            move |_: &mut Window, _: &mut App| {
                rf_win::sta::run(move |_| {
                    if let Err(e) = rf_win::shell::open(Path::new(uri)) {
                        log::warn!("outside menu, {uri}: {e:#}");
                    }
                })
            }
        };
        v.push(Item::Separator);
        v.push(Item::action(t!("Görüntü ayarları"), icon(L::Monitor), page("ms-settings:display")));
        v.push(Item::action(t!("Kişiselleştir"), icon(L::Palette), page("ms-settings:personalization")));
    }
    v.push(Item::Separator);
    v.push(more_row());
    let quick = vec![
        Quick::new(L::ClipboardPaste, t!("Yapıştır  (Ctrl+V)"), can_paste, shell_verb(ShellTarget::Background(folder.clone()), "paste")).key('p'),
        Quick::new(L::Wrench, t!("Özellikler  (Alt+Enter)"), true, shell_verb(ShellTarget::One(folder.clone()), "properties")).key('r'),
    ];
    Menu { quick, items: v }
}

/// Fills "Open with", "New" and "Show more options" as the shell's parts come (the file list's own menu does the same in
/// `open_context_menu`, for its list).
fn fill(menu: WeakEntity<fluent_menu::MenuView>, me: Me, click: Clicked, job: MenuJob, cx: &mut App) {
    let MenuJob { first, later, open_with } = job;
    if !click.items.is_empty() {
        let (menu, items) = (menu.clone(), click.items.clone());
        let ext = rf_win::openwith::ext_for_items(&items);
        cx.spawn(async move |cx| {
            let apps = open_with.await.unwrap_or_default();
            cx.update(|cx| {
                let mut rows: Vec<Item> = ext.map(|ext| apps.iter().map(|a| open_with_row(a, ext.clone(), items.clone(), cx)).collect()).unwrap_or_default();
                let one = items[0].clone();
                rows.push(Item::action(t!("Başka bir uygulama seç"), icon(L::LayoutGrid), move |_, _| {
                    let one = one.clone();
                    rf_win::sta::run(move |_| {
                        let _ = rf_win::shell::open_with(&one);
                    });
                }));
                let _ = menu.update(cx, |m, cx| m.set_pending("openwith", Pending::Ready(Rc::new(rows)), cx));
            });
        })
        .detach();
    }
    let background = click.items.is_empty();
    let names = variable_names(&click.items, &click.folder);
    cx.spawn(async move |cx| {
        let (built, packaged) = first.await.unwrap_or_else(|_| (Err("cancelled".into()), Vec::new()));
        let session = built.as_ref().ok().map(|(s, _)| *s);
        cx.update(|cx| {
            let (more, new) = match built {
                Ok((session, shell)) => {
                    let new = shell.iter().find(|it| it.children.iter().any(|c| c.verb.eq_ignore_ascii_case("NewFolder"))).filter(|_| background).map(|it| it.children.clone());
                    let new = new.map_or(Pending::Failed, |rows| Pending::Ready(Rc::new(new_rows(session, &tidy(rows), &click, cx))));
                    (split_shell_items(&me, session, shell, background, &[], cx).0, new)
                }
                Err(e) => {
                    log::warn!("outside menu, shell: {e}");
                    (Pending::Failed, Pending::Failed)
                }
            };
            let more = with_packaged(packaged, more, &cx.global::<crate::settings::Settings>().menu, &names);
            let _ = menu.update(cx, |m, cx| {
                m.set_pending("more", more, cx);
                if background {
                    m.set_pending("new", new, cx);
                }
            });
        });
        let filled = later.await.unwrap_or_else(|_| Err("cancelled".into()));
        let Some(session) = session else { return };
        cx.update(|cx| {
            for (k, children) in filled.unwrap_or_default() {
                let rows = Pending::Ready(Rc::new(to_items(&me, session, &tidy(children), cx)));
                if let Some(&key) = DEFERRED_KEYS.get(k as usize) {
                    let _ = menu.update(cx, |m, cx| m.set_pending(key, rows, cx));
                }
            }
        });
    })
    .detach();
}

/// The shell's own "New" rows: each makes its item, whose name is then open for editing in Explorer's list, as after Explorer's "New".
fn new_rows(session: u64, rows: &[ShellItem], click: &Clicked, cx: &mut App) -> Vec<Item> {
    rows.iter()
        .map(|it| {
            if it.separator {
                return Item::Separator;
            }
            let picture = it.icon.as_ref().map(|i| fluent_menu::shell_menu_icon(i, cx)).unwrap_or(MenuIcon::None);
            let (id, view, folder) = (it.id, click.view, click.folder.clone());
            let make_folder = it.verb.eq_ignore_ascii_case("NewFolder");
            Item::action(it.label.clone(), picture, move |_, _| {
                let folder = folder.clone();
                rf_win::sta::run_menu(move |owner| {
                    let before = names_in(&folder);
                    if make_folder {
                        let dir = rf_win::fileops::unique_name(&folder, t!("Yeni klasör"), "");
                        if let Err(e) = std::fs::create_dir(&dir) {
                            log::warn!("outside menu, new folder: {e}");
                        }
                    } else if let Err(e) = rf_win::ctxmenu::invoke(owner, session, id, cursor()) {
                        log::warn!("outside menu, new: {e:#}");
                    }
                    // (waiting for the list to show it is not this thread's work: it holds the next menu)
                    std::thread::spawn(move || {
                        if let Some(name) = only_new(&before, &names_in(&folder)) {
                            view.name_new(&folder.join(name));
                        }
                    });
                });
            })
            .enabled(it.enabled)
            .mnemonic(it.mnemonic)
        })
        .collect()
}

fn names_in(dir: &Path) -> std::collections::HashSet<std::ffi::OsString> {
    std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.file_name()).collect()).unwrap_or_default()
}

/// The one name that is in `after` and was not in `before`; none when several came (another program writes there too).
fn only_new(before: &std::collections::HashSet<std::ffi::OsString>, after: &std::collections::HashSet<std::ffi::OsString>) -> Option<std::ffi::OsString> {
    let mut new = after.difference(before);
    let first = new.next()?;
    new.next().is_none().then(|| first.clone())
}

#[cfg(test)]
mod tests {
    use super::only_new;

    #[test]
    fn the_new_item_is_named_only_when_it_is_the_only_one() {
        let set = |v: &[&str]| v.iter().map(std::ffi::OsString::from).collect();
        assert_eq!(only_new(&set(&["a"]), &set(&["a", "New folder"])), Some("New folder".into()));
        assert_eq!(only_new(&set(&["a"]), &set(&["a"])), None);
        assert_eq!(only_new(&set(&[]), &set(&["a", "b"])), None);
        assert_eq!(only_new(&set(&["a", "b"]), &set(&["a"])), None);
    }
}
