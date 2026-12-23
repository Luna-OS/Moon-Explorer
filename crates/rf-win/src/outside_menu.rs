//! Moon Explorer's right-click menu outside Moon Explorer: in File Explorer's windows and on Windows' desktop (Settings › Context menu ›
//! "Moon menu in File Explorer and on the desktop", off by default).
//!
//! HOW. Windows has no way to put another menu in the place of its own, so the click is taken before Explorer sees it: a low-level
//! mouse hook on a thread of its own (nothing else runs there: a hook that is slow holds up the mouse of the whole PC). It only looks
//! at the window under the pointer when the right button goes down ([`over_file_view`]) and keeps the press back when that is a file
//! list. What was clicked is asked on another thread: UI Automation says whether an item or the empty area is under the pointer and
//! selects the item, as Explorer's own right click does, then the shell view gives the paths.
//!
//! OVERLAYS. A program can lay an unseen window over the whole screen that lets the mouse through (the graphics driver's, a chat's). The
//! click goes past it, but UI Automation names that window as what is under the pointer. So an answer from another process than the
//! list's is not taken, and the list itself is asked what it has there ([`in_the_list`]). The desktop's icons are always asked of their
//! list view: on one PC UI Automation knew nothing at any point of a desktop (the log said "not on an item or the empty area").
//!
//! NO RIGHT CLICK IS LOST. Whatever is not ours is played back to Explorer: a drag with the right button (the press, as soon as the
//! pointer moves), a column header, a scroll bar, an item without a path (This PC, the Recycle Bin), or anything that could not be
//! read. Shift or Ctrl held at the press is Windows' own menu, always.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, PROPERTYKEY, WPARAM};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IDataObject};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, CUIAutomation, IAccessible, IUIAutomation, IUIAutomationElement, IUIAutomationSelectionItemPattern, TreeScope_Descendants,
    UIA_BoundingRectanglePropertyId, UIA_ButtonControlTypeId, UIA_ControlTypePropertyId, UIA_DataGridControlTypeId,
    UIA_DataItemControlTypeId, UIA_HeaderControlTypeId, UIA_HeaderItemControlTypeId, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
    UIA_ScrollBarControlTypeId, UIA_SelectionItemPatternId, UIA_SplitButtonControlTypeId, UIA_ThumbControlTypeId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
    SendInput, VK_CONTROL, VK_SHIFT,
};
use windows::Win32::UI::Shell::{
    FOLDERVIEWMODE, FVM_DETAILS, FVM_ICON, FVM_LIST, FVM_TILE, IFolderView2, IPersistFolder2, IShellItemArray, IShellView, SHCreateShellItemArrayFromDataObject,
    ILFindLastID, SHGetNameFromIDList, SHParseDisplayName, SIGDN_FILESYSPATH, SORT_ASCENDING, SORT_DESCENDING, SORTCOLUMN, SVGIO_ALLVIEW, SVGIO_SELECTION, SVSI_DESELECTOTHERS,
    SVSI_EDIT, SVSI_ENSUREVISIBLE, SVSI_FOCUSED, SVSI_SELECT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GA_PARENT, GA_ROOT, GetAncestor, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowThreadProcessId, HHOOK, MSG, MSLLHOOKSTRUCT, OBJID_CLIENT, PM_NOREMOVE, PeekMessageW,
    PostThreadMessageW, SM_CXDRAG, SM_CYDRAG, SM_SWAPBUTTON, SetCursorPos, SetForegroundWindow, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WM_LBUTTONDOWN,
    WM_MBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_XBUTTONDOWN, WindowFromPoint,
};
use windows::core::{GUID, Interface, PCSTR};

use crate::look::target::{TargetKind, class_of, classify, shell_view};

/// Marks the mouse input this module sends itself, so that the hook lets it through ("MoonMenu").
const OURS: usize = 0x4D6F_6F6E;

// ---------------------------------------------------------------- the press (pure)

/// What the hook does with one mouse message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Not ours: on to Windows.
    Pass,
    /// Kept back.
    Keep,
    /// The press kept back is played back now, and this message goes on to Windows.
    GiveBack,
    /// A right click on a file list ended: kept back, and the menu is asked for where it began.
    Menu((i32, i32)),
}

/// The right button's press, from down to up.
#[derive(Debug, Default)]
pub struct Press {
    /// Where the press kept back began.
    held: Option<(i32, i32)>,
}

impl Press {
    /// The right button went down at `at`; `ours`: over a file list, without Shift or Ctrl.
    pub fn down(&mut self, at: (i32, i32), ours: bool) -> Step {
        self.held = ours.then_some(at);
        if ours { Step::Keep } else { Step::Pass }
    }

    /// The pointer moved to `at`. Past `slop` (Windows' own drag distance) it is a drag with the right button, which is Explorer's.
    pub fn moved(&mut self, at: (i32, i32), slop: (i32, i32)) -> Step {
        match self.held {
            Some(from) if (at.0 - from.0).abs() > slop.0 || (at.1 - from.1).abs() > slop.1 => {
                self.held = None;
                Step::GiveBack
            }
            _ => Step::Pass,
        }
    }

    /// Another button went down, or the wheel turned, while the press was kept back.
    pub fn other(&mut self) -> Step {
        if self.held.take().is_some() { Step::GiveBack } else { Step::Pass }
    }

    pub fn up(&mut self) -> Step {
        match self.held.take() {
            Some(from) => Step::Menu(from),
            None => Step::Pass,
        }
    }
}

/// Whether the window classes from the one under the pointer up to its top-level window (`chain`) are a file list of Explorer or of the
/// desktop. The navigation pane, the address bar, a name being edited and the lists of Open / Save windows are not.
pub fn over_file_view(chain: &[String]) -> bool {
    let (Some(leaf), Some(root)) = (chain.first(), chain.last()) else { return false };
    let view = chain.iter().any(|c| c == "SHELLDLL_DefView");
    let list = matches!(leaf.as_str(), "DirectUIHWND" | "SysListView32" | "SHELLDLL_DefView");
    list && view && matches!(classify(root, "", view, false), TargetKind::Explorer | TargetKind::Desktop)
}

/// What is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// An item: how many steps up from the element under the pointer it is.
    Item(usize),
    /// The empty area: the list, as [`Place::Item`].
    Empty(usize),
    /// A header, a scroll bar.
    Other,
    /// Nothing known.
    Unknown,
}

/// The place, from the control types of the element under the pointer and of those around it, from the inside out.
pub fn place_of(types: &[i32]) -> Place {
    for (i, &t) in types.iter().enumerate() {
        if t == UIA_ListItemControlTypeId.0 || t == UIA_DataItemControlTypeId.0 {
            return Place::Item(i);
        }
        if t == UIA_ListControlTypeId.0 || t == UIA_DataGridControlTypeId.0 {
            return Place::Empty(i);
        }
        let other = [UIA_HeaderControlTypeId, UIA_HeaderItemControlTypeId, UIA_ScrollBarControlTypeId, UIA_ThumbControlTypeId, UIA_ButtonControlTypeId, UIA_SplitButtonControlTypeId];
        if other.iter().any(|o| o.0 == t) {
            return Place::Other;
        }
    }
    Place::Unknown
}

// ---------------------------------------------------------------- the hook

/// A right click on a file list, with what it was on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clicked {
    pub view: View,
    /// Where, in screen pixels.
    pub at: (i32, i32),
    pub folder: PathBuf,
    /// The selected items; empty: the folder's empty area.
    pub items: Vec<PathBuf>,
}

struct HookState {
    press: Press,
    slop: (i32, i32),
    tx: Sender<(i32, i32)>,
}

thread_local! {
    static STATE: std::cell::RefCell<Option<HookState>> = const { std::cell::RefCell::new(None) };
}

fn key_down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

/// The classes of the window at `at` and of its parents, up to the top-level one.
fn chain_at(at: POINT) -> Vec<String> {
    let mut h = unsafe { WindowFromPoint(at) };
    let root = unsafe { GetAncestor(h, GA_ROOT) };
    let mut out = Vec::new();
    while !h.is_invalid() && out.len() < 16 {
        out.push(class_of(h));
        if h == root {
            break;
        }
        h = unsafe { GetAncestor(h, GA_PARENT) };
    }
    out
}

/// Sends mouse buttons as if pressed, marked as ours. With the buttons swapped in Windows' settings the right button's click is the
/// left button's event.
fn send_buttons(down: bool, up: bool) {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let (d, u) = if swapped { (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP) } else { (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP) };
    let input = |flags: MOUSE_EVENT_FLAGS| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, dwExtraInfo: OURS, ..Default::default() } } };
    let inputs: Vec<INPUT> = [(down, d), (up, u)].into_iter().filter(|(on, _)| *on).map(|(_, f)| input(f)).collect();
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
}

/// Gives a whole right click back to the window it was meant for: Windows' own menu opens.
pub fn click_for_windows(at: (i32, i32)) {
    unsafe {
        let _ = SetCursorPos(at.0, at.1);
    }
    send_buttons(true, true);
}

fn step_of(st: &mut HookState, msg: u32, info: &MSLLHOOKSTRUCT) -> Step {
    let at = (info.pt.x, info.pt.y);
    match msg {
        WM_RBUTTONDOWN => {
            let ours = !key_down(VK_SHIFT.0) && !key_down(VK_CONTROL.0) && over_file_view(&chain_at(info.pt));
            st.press.down(at, ours)
        }
        WM_RBUTTONUP => st.press.up(),
        WM_MOUSEMOVE => st.press.moved(at, st.slop),
        WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL => st.press.other(),
        _ => Step::Pass,
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if info.dwExtraInfo != OURS {
            let step = STATE.with(|s| {
                let mut s = s.borrow_mut();
                let Some(st) = s.as_mut() else { return Step::Pass };
                let step = step_of(st, wparam.0 as u32, info);
                if let Step::Menu(at) = step
                    && st.tx.send(at).is_err()
                {
                    // (nobody is left to open a menu: Windows' own)
                    click_for_windows(at);
                }
                step
            });
            match step {
                Step::Pass => {}
                Step::GiveBack => send_buttons(true, false),
                Step::Keep | Step::Menu(_) => return LRESULT(1),
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

struct Running {
    thread: u32,
    hook: JoinHandle<()>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

/// Turns the menu outside on or off. `open` is called on a thread of this module's with each click that is ours; what it does not take
/// (it returns false) goes back to Windows.
pub fn set(on: bool, open: impl Fn(Clicked) -> bool + Send + 'static) {
    let mut running = RUNNING.lock().unwrap_or_else(|p| p.into_inner());
    if on == running.is_some() {
        return;
    }
    if let Some(r) = running.take() {
        unsafe {
            let _ = PostThreadMessageW(r.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        let _ = r.hook.join();
        return;
    }
    let (tx, rx) = channel::<(i32, i32)>();
    let reader = std::thread::Builder::new().name("outside-menu".into()).spawn(move || {
        crate::shell::ensure_com();
        for at in rx {
            let taken = match read_click(at) {
                Ok(c) => open(c),
                Err(e) => {
                    log::info!("outside menu: left to Windows ({e:#})");
                    false
                }
            };
            if !taken {
                click_for_windows(at);
            }
        }
    });
    if let Err(e) = reader {
        log::warn!("outside menu: {e}");
        return;
    }
    let (ready_tx, ready_rx) = channel::<Option<u32>>();
    let hook = std::thread::Builder::new().name("outside-menu-hook".into()).spawn(move || hook_thread(tx, ready_tx));
    let Ok(hook) = hook else { return };
    if let Ok(Some(thread)) = ready_rx.recv() {
        *running = Some(Running { thread, hook });
    }
}

fn hook_thread(tx: Sender<(i32, i32)>, ready: Sender<Option<u32>>) {
    let slop = unsafe { (GetSystemMetrics(SM_CXDRAG).max(4), GetSystemMetrics(SM_CYDRAG).max(4)) };
    STATE.with(|s| *s.borrow_mut() = Some(HookState { press: Press::default(), slop, tx }));
    let hook: Option<HHOOK> = match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) } {
        Ok(h) => Some(h),
        Err(e) => {
            log::warn!("outside menu: the mouse hook could not be set: {e}");
            None
        }
    };
    let mut msg = MSG::default();
    // (the thread's queue has to exist before the stop message can be posted to it)
    unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
    }
    let _ = ready.send(hook.is_some().then(|| unsafe { GetCurrentThreadId() }));
    if let Some(hook) = hook {
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        unsafe {
            let _ = UnhookWindowsHookEx(hook);
        }
    }
    // the sender goes with the state, and the reading thread ends with it. A press kept back at this moment is given back whole.
    let left = STATE.with(|s| s.borrow_mut().take());
    if left.is_some_and(|mut st| st.press.other() == Step::GiveBack) {
        send_buttons(true, false);
    }
}

// ---------------------------------------------------------------- what was clicked

/// A file list of Explorer or of the desktop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub desktop: bool,
    /// The top-level window.
    pub hwnd: isize,
}

impl View {
    fn shell(self) -> anyhow::Result<IShellView> {
        let kind = if self.desktop { TargetKind::Desktop } else { TargetKind::Explorer };
        shell_view(kind, self.hwnd).ok_or_else(|| anyhow::anyhow!("no shell view"))
    }

    /// Brings the window to the front and waits a moment until it is there; whether it is.
    fn bring_forward(self) -> bool {
        let front = || unsafe { GetForegroundWindow() }.0 as isize == self.hwnd;
        if front() {
            return true;
        }
        if self.desktop {
            // (only the keyboard: the desktop's window must not be put over the others, not even for a moment)
            unsafe {
                let theirs = GetWindowThreadProcessId(GetForegroundWindow(), None);
                let mine = GetCurrentThreadId();
                let attached = theirs != 0 && theirs != mine && AttachThreadInput(mine, theirs, true).as_bool();
                let _ = SetForegroundWindow(self.window());
                if attached {
                    let _ = AttachThreadInput(mine, theirs, false);
                }
            }
        } else {
            crate::window::bring_to_front_quietly(self.hwnd);
        }
        for _ in 0..20 {
            if front() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    }
}

/// What was found under the pointer.
enum Hit {
    Item(IUIAutomationElement),
    /// An item, by its number in the view.
    Row(i32),
    Empty(Option<IUIAutomationElement>),
    Other,
}

fn process_of(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

/// What is at `pt`, a point of the file list `list` whose view shows `count` items.
fn hit_at(automation: &IUIAutomation, list: HWND, pt: POINT, count: i32) -> anyhow::Result<Hit> {
    // the desktop's icons are a plain list view, which answers this at once (0: the list, else an item's number from 1)
    if class_of(list) == "SysListView32"
        && let Some(n) = list_view_hit(list, pt)
    {
        return Ok(if n > 0 { Hit::Row(n - 1) } else { Hit::Empty(None) });
    }
    let seen = under_pointer(automation, list, pt);
    match seen {
        Ok(hit) => Ok(hit),
        Err(why) => {
            let hit = in_the_list(automation, list, pt, count);
            // (what was in the way, for a report: the menu works all the same when the list answers)
            match &hit {
                Ok(_) => log::info!("outside menu: the list itself was asked ({why:#})"),
                Err(e) => log::warn!("outside menu: nothing known under the pointer ({why:#}; the list: {e:#})"),
            }
            hit
        }
    }
}

/// UI Automation's answer for the screen's point, when it is about the list; an error says what it was about instead.
fn under_pointer(automation: &IUIAutomation, list: HWND, pt: POINT) -> anyhow::Result<Hit> {
    let walker = unsafe { automation.ControlViewWalker() }?;
    let first = unsafe { automation.ElementFromPoint(pt) }?;
    let pid = unsafe { first.CurrentProcessId() }.unwrap_or(0) as u32;
    let mut around: Vec<IUIAutomationElement> = vec![first];
    while around.len() < 8
        && let Ok(parent) = unsafe { walker.GetParentElement(&around[around.len() - 1]) }
    {
        around.push(parent);
    }
    let types: Vec<i32> = around.iter().map(|e| unsafe { e.CurrentControlType() }.map(|t| t.0).unwrap_or(0)).collect();
    let place = if pid == process_of(list) { place_of(&types) } else { Place::Unknown };
    Ok(match place {
        Place::Item(i) => Hit::Item(around.swap_remove(i)),
        Place::Empty(i) => Hit::Empty(Some(around.swap_remove(i))),
        Place::Other | Place::Unknown => {
            let class = unsafe { around[0].CurrentClassName() }.map(|c| c.to_string()).unwrap_or_default();
            anyhow::bail!("the screen's point belongs to process {pid}, class {class:?}, types {types:?}; the list to process {}", process_of(list))
        }
    })
}

/// What the list itself has at `pt`, whatever lies over it on the screen: the items it shows, by where they are.
fn in_the_list(automation: &IUIAutomation, list: HWND, pt: POINT, count: i32) -> anyhow::Result<Hit> {
    let root = unsafe { automation.ElementFromHandle(list) }?;
    let kinds = [UIA_ListItemControlTypeId, UIA_DataItemControlTypeId, UIA_HeaderControlTypeId, UIA_HeaderItemControlTypeId, UIA_ScrollBarControlTypeId];
    let mut any = unsafe { automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kinds[0].0)) }?;
    for k in &kinds[1..] {
        let one = unsafe { automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(k.0)) }?;
        any = unsafe { automation.CreateOrCondition(&any, &one) }?;
    }
    let cache = unsafe { automation.CreateCacheRequest() }?;
    unsafe {
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        cache.AddProperty(UIA_ControlTypePropertyId)?;
    }
    let found = unsafe { root.FindAllBuildCache(TreeScope_Descendants, &any, &cache) }?;
    let (mut item, mut items) = (None, 0);
    for i in 0..unsafe { found.Length() }? {
        let e = unsafe { found.GetElement(i) }?;
        let (rect, kind) = unsafe { (e.CachedBoundingRectangle()?, e.CachedControlType()?) };
        let is_item = kind == UIA_ListItemControlTypeId || kind == UIA_DataItemControlTypeId;
        items += is_item as i32;
        if pt.x < rect.left || pt.x >= rect.right || pt.y < rect.top || pt.y >= rect.bottom {
            continue;
        }
        if !is_item {
            return Ok(Hit::Other);
        }
        item = Some(e);
    }
    // (a list that tells of none of its items cannot say that a place is empty)
    anyhow::ensure!(items > 0 || count == 0, "the list tells of none of its {count} items");
    Ok(item.map_or(Hit::Empty(Some(root)), Hit::Item))
}

/// The number of the item a list view has at `pt` (from 1), 0 for its empty area.
fn list_view_hit(list: HWND, pt: POINT) -> Option<i32> {
    let mut acc: Option<IAccessible> = None;
    unsafe { AccessibleObjectFromWindow(list, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut acc as *mut _ as *mut _) }.ok()?;
    let hit = unsafe { acc?.accHitTest(pt.x, pt.y) }.ok()?;
    (hit.vt() == VT_I4).then(|| i32::try_from(&hit).ok()).flatten().filter(|n| *n >= 0)
}

fn read_click(at: (i32, i32)) -> anyhow::Result<Clicked> {
    let pt = POINT { x: at.0, y: at.1 };
    let list = unsafe { WindowFromPoint(pt) };
    let root = unsafe { GetAncestor(list, GA_ROOT) };
    let view = View { desktop: matches!(class_of(root).as_str(), "Progman" | "WorkerW"), hwnd: root.0 as isize };
    let automation: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL) }?;
    let shell = view.shell()?;
    let folder_view: IFolderView2 = shell.cast()?;
    let hit = hit_at(&automation, list, pt, unsafe { folder_view.ItemCount(SVGIO_ALLVIEW) }?)?;
    // The window comes to the front first, as with a click of Explorer's own. Were it brought there by the focus set below, a moment
    // after the menu opened, the menu would lose the front and close at once.
    let in_front = view.bring_forward();
    let on_item = matches!(hit, Hit::Item(_) | Hit::Row(_));
    match hit {
        // an item of the selection keeps the selection, any other becomes it
        Hit::Item(item) => {
            let pattern: IUIAutomationSelectionItemPattern = unsafe { item.GetCurrentPatternAs(UIA_SelectionItemPatternId) }?;
            if !unsafe { pattern.CurrentIsSelected() }?.as_bool() {
                unsafe { pattern.Select() }?;
            }
            if in_front {
                let _ = unsafe { item.SetFocus() };
            }
        }
        Hit::Row(n) => {
            let pidl = unsafe { folder_view.Item(n) }?;
            let state = unsafe { folder_view.GetSelectionState(pidl) };
            unsafe { CoTaskMemFree(Some(pidl as *const _)) };
            if state? & SVSI_SELECT.0 as u32 == 0 {
                unsafe { folder_view.SelectItem(n, (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_FOCUSED.0) as u32) }?;
            }
        }
        Hit::Empty(list) => {
            unsafe { shell.SelectItem(std::ptr::null(), SVSI_DESELECTOTHERS.0 as u32) }?;
            if in_front && let Some(list) = list {
                let _ = unsafe { list.SetFocus() };
            }
        }
        Hit::Other => anyhow::bail!("on a header or a scroll bar"),
    }
    let folder = folder_of(&shell).or_else(|| view.desktop.then(desktop_folder).flatten()).ok_or_else(|| anyhow::anyhow!("no folder on the disk"))?;
    let items = if on_item { selected_paths(&shell)? } else { Vec::new() };
    Ok(Clicked { view, at, folder, items })
}

/// The folder a view shows, when it is one on the disk.
fn folder_of(shell: &IShellView) -> Option<PathBuf> {
    let view: IFolderView2 = shell.cast().ok()?;
    let folder: IPersistFolder2 = unsafe { view.GetFolder() }.ok()?;
    let pidl = unsafe { folder.GetCurFolder() }.ok()?;
    let name = unsafe { SHGetNameFromIDList(pidl, SIGDN_FILESYSPATH) };
    unsafe { CoTaskMemFree(Some(pidl as *const _)) };
    let name = name.ok()?;
    let text = unsafe { name.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(name.0 as *const _)) };
    text.filter(|t| !t.is_empty()).map(PathBuf::from)
}

fn desktop_folder() -> Option<PathBuf> {
    crate::known::KnownFolder::Desktop.path()
}

/// The selected items' paths; an error when one has none (This PC, the Recycle Bin): Windows' own menu knows what to do with it.
fn selected_paths(shell: &IShellView) -> anyhow::Result<Vec<PathBuf>> {
    let data: IDataObject = unsafe { shell.GetItemObject(SVGIO_SELECTION) }?;
    let items: IShellItemArray = unsafe { SHCreateShellItemArrayFromDataObject(&data) }?;
    let mut out = Vec::new();
    for i in 0..unsafe { items.GetCount() }? {
        let name = unsafe { items.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH) }?;
        let text = unsafe { name.to_string() };
        unsafe { CoTaskMemFree(Some(name.0 as *const _)) };
        out.push(PathBuf::from(text?));
    }
    anyhow::ensure!(!out.is_empty(), "nothing is selected");
    Ok(out)
}

// ---------------------------------------------------------------- what Explorer's own view does for the menu

/// How a view shows its items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    LargeIcons,
    MediumIcons,
    SmallIcons,
    List,
    Details,
    Tiles,
}

impl Layout {
    fn mode(self) -> (FOLDERVIEWMODE, i32) {
        match self {
            Layout::LargeIcons => (FVM_ICON, 96),
            Layout::MediumIcons => (FVM_ICON, 48),
            Layout::SmallIcons => (FVM_ICON, 32),
            Layout::List => (FVM_LIST, 16),
            Layout::Details => (FVM_DETAILS, 16),
            Layout::Tiles => (FVM_TILE, 48),
        }
    }
}

/// What a view is sorted by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Modified,
    Type,
    Size,
}

impl SortBy {
    fn key(self) -> PROPERTYKEY {
        // (the shell's storage properties: PKEY_ItemNameDisplay, PKEY_DateModified, PKEY_ItemTypeText, PKEY_Size)
        let pid = match self {
            SortBy::Name => 10,
            SortBy::Modified => 14,
            SortBy::Type => 4,
            SortBy::Size => 12,
        };
        PROPERTYKEY { fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac), pid }
    }
}

/// Things the menu asks of the view it was opened over. All of them block (they are calls into Explorer): off the interface thread.
impl View {
    /// Runs a command on the view's selection as Explorer's own menu would ("cut", "delete", "properties"); `None`: what a double click does.
    pub fn verb(self, verb: Option<&str>) -> anyhow::Result<()> {
        crate::shell::ensure_com();
        let view: IFolderView2 = self.shell()?.cast()?;
        let text = verb.map(std::ffi::CString::new).transpose()?;
        let verb = text.as_ref().map_or(PCSTR::null(), |t| PCSTR(t.as_ptr() as *const u8));
        self.bring_forward();
        Ok(unsafe { view.InvokeVerbOnSelection(verb) }?)
    }

    /// Starts renaming the selection in the list itself.
    pub fn rename(self) -> anyhow::Result<()> {
        crate::shell::ensure_com();
        let view: IFolderView2 = self.shell()?.cast()?;
        // (the name's box needs the keyboard)
        self.bring_forward();
        Ok(unsafe { view.DoRename() }?)
    }

    /// Selects a new item of the folder and opens its name for editing, as Explorer does after its own "New". The view hears of the item
    /// a moment after it was made, so it is asked for a while. False: it never showed there.
    pub fn name_new(self, path: &std::path::Path) -> bool {
        crate::shell::ensure_com();
        let Ok(shell) = self.shell() else { return false };
        let name = crate::wide::wide(path);
        self.bring_forward();
        for _ in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(80));
            let mut pidl = std::ptr::null_mut();
            if unsafe { SHParseDisplayName(windows::core::PCWSTR(name.as_ptr()), None, &mut pidl, 0, None) }.is_err() {
                continue;
            }
            let flags = SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0 | SVSI_EDIT.0;
            let done = unsafe { shell.SelectItem(ILFindLastID(pidl), flags as u32) }.is_ok();
            unsafe { CoTaskMemFree(Some(pidl as *const _)) };
            if done {
                return true;
            }
        }
        false
    }

    pub fn refresh(self) -> anyhow::Result<()> {
        crate::shell::ensure_com();
        Ok(unsafe { self.shell()?.Refresh() }?)
    }

    pub fn set_layout(self, layout: Layout) -> anyhow::Result<()> {
        crate::shell::ensure_com();
        let view: IFolderView2 = self.shell()?.cast()?;
        let (mode, icon) = layout.mode();
        Ok(unsafe { view.SetViewModeAndIconSize(mode, icon) }?)
    }

    /// Sorts by `by`; the column it is sorted by already turns the order round.
    pub fn sort_by(self, by: SortBy) -> anyhow::Result<()> {
        crate::shell::ensure_com();
        let view: IFolderView2 = self.shell()?.cast()?;
        let mut now = [SORTCOLUMN::default()];
        let known = unsafe { view.GetSortColumnCount() }.is_ok_and(|n| n >= 1) && unsafe { view.GetSortColumns(&mut now) }.is_ok();
        let turn = known && now[0].propkey == by.key() && now[0].direction == SORT_ASCENDING;
        let direction = if turn { SORT_DESCENDING } else { SORT_ASCENDING };
        Ok(unsafe { view.SetSortColumns(&[SORTCOLUMN { propkey: by.key(), direction }]) }?)
    }

    /// Gives the keyboard back to the window.
    pub fn focus(self) {
        self.bring_forward();
    }

    pub fn window(self) -> HWND {
        HWND(self.hwnd as *mut _)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chain(c: &[&str]) -> Vec<String> {
        c.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_click_on_a_file_list_asks_for_the_menu_where_it_began() {
        let mut p = Press::default();
        assert_eq!(p.down((10, 20), true), Step::Keep);
        assert_eq!(p.moved((12, 21), (4, 4)), Step::Pass);
        assert_eq!(p.up(), Step::Menu((10, 20)));
        // (one press, one menu)
        assert_eq!(p.up(), Step::Pass);
    }

    #[test]
    fn a_drag_with_the_right_button_is_given_back_once() {
        let mut p = Press::default();
        p.down((10, 20), true);
        assert_eq!(p.moved((15, 20), (4, 4)), Step::GiveBack);
        assert_eq!(p.moved((40, 20), (4, 4)), Step::Pass);
        assert_eq!(p.up(), Step::Pass, "Explorer saw the press, so it gets the release too");
    }

    #[test]
    fn another_button_gives_the_press_back_and_other_places_are_left_alone() {
        let mut p = Press::default();
        p.down((0, 0), true);
        assert_eq!(p.other(), Step::GiveBack);
        assert_eq!(p.up(), Step::Pass);
        assert_eq!(p.down((0, 0), false), Step::Pass);
        assert_eq!(p.moved((99, 99), (4, 4)), Step::Pass);
        assert_eq!(p.other(), Step::Pass);
        assert_eq!(p.up(), Step::Pass);
    }

    #[test]
    fn only_the_file_lists_of_explorer_and_the_desktop_are_ours() {
        assert!(over_file_view(&chain(&["DirectUIHWND", "SHELLDLL_DefView", "DUIViewWndClassName", "ShellTabWindowClass", "CabinetWClass"])));
        assert!(over_file_view(&chain(&["SysListView32", "SHELLDLL_DefView", "Progman"])));
        assert!(over_file_view(&chain(&["SysListView32", "SHELLDLL_DefView", "WorkerW"])));
        // the navigation pane, a name being edited, an Open window, another program, the taskbar
        assert!(!over_file_view(&chain(&["SysTreeView32", "NamespaceTreeControl", "DUIViewWndClassName", "CabinetWClass"])));
        assert!(!over_file_view(&chain(&["Edit", "DirectUIHWND", "SHELLDLL_DefView", "CabinetWClass"])));
        assert!(!over_file_view(&chain(&["DirectUIHWND", "SHELLDLL_DefView", "DUIViewWndClassName", "#32770"])));
        assert!(!over_file_view(&chain(&["Chrome_RenderWidgetHostHWND", "Chrome_WidgetWin_1"])));
        assert!(!over_file_view(&chain(&["Shell_TrayWnd"])));
        assert!(!over_file_view(&[]));
    }

    #[test]
    fn a_cell_is_its_item_and_a_header_or_scroll_bar_is_neither() {
        let (item, list, group, edit, pane) = (UIA_ListItemControlTypeId.0, UIA_ListControlTypeId.0, 50026, 50004, 50033);
        assert_eq!(place_of(&[item, list, pane]), Place::Item(0));
        assert_eq!(place_of(&[edit, item, group, list]), Place::Item(1));
        assert_eq!(place_of(&[list, pane]), Place::Empty(0));
        assert_eq!(place_of(&[group, list]), Place::Empty(1));
        assert_eq!(place_of(&[UIA_HeaderItemControlTypeId.0, UIA_HeaderControlTypeId.0, list]), Place::Other);
        assert_eq!(place_of(&[UIA_ThumbControlTypeId.0, UIA_ScrollBarControlTypeId.0, list]), Place::Other);
        assert_eq!(place_of(&[pane]), Place::Unknown);
        assert_eq!(place_of(&[]), Place::Unknown);
    }

    /// What is read at the points of `MOON_POINTS` ("38,130;600,420") of the screen as it is now, from the screen and from the list itself.
    #[test]
    #[ignore = "reads the screen and changes the selection in Explorer"]
    fn reads_the_points_of_the_screen() {
        crate::shell::ensure_com();
        for p in std::env::var("MOON_POINTS").unwrap().split(';') {
            let (x, y) = p.split_once(',').unwrap();
            let at = (x.trim().parse().unwrap(), y.trim().parse().unwrap());
            let pt = POINT { x: at.0, y: at.1 };
            let list = unsafe { WindowFromPoint(pt) };
            let automation: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL) }.unwrap();
            let name = |h: anyhow::Result<Hit>| match h {
                Ok(Hit::Item(e)) => format!("item {:?}", unsafe { e.CurrentName() }.map(|n| n.to_string())),
                Ok(Hit::Row(n)) => format!("row {n}"),
                Ok(Hit::Empty(_)) => "empty".into(),
                Ok(Hit::Other) => "other".into(),
                Err(e) => format!("error: {e:#}"),
            };
            println!("{p}: chain {:?}", chain_at(pt));
            println!("  screen: {}", name(under_pointer(&automation, list, pt)));
            println!("  list:   {}", name(in_the_list(&automation, list, pt, 0)));
            println!("  view:   {:?}", list_view_hit(list, pt));
            println!("  read:   {:?}", read_click(at).map(|c| (c.folder, c.items)));
        }
    }

    /// The hook goes on and off (as the switch in Settings does), more than once.
    #[test]
    fn the_hook_starts_and_stops() {
        for _ in 0..2 {
            set(true, |_| false);
            set(false, |_| false);
            assert!(RUNNING.lock().unwrap().is_none());
        }
    }
}
