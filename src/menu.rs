use objc2::{
    define_class, msg_send, rc::Retained, runtime::NSObject, sel, DefinedClass, MainThreadOnly,
};
use objc2_app_kit::{NSAlert, NSApplication, NSMenu, NSMenuItem, NSTextField, NSView};
use objc2_app_kit::{
    NSLayoutAttribute, NSSegmentSwitchTracking, NSSegmentedControl,
    NSTitlebarAccessoryViewController,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::{event_loop::EventLoopProxy, window::Window as AppWindow};

use crate::{
    palette::{PaletteOutcome, ScrollCommand, WindowCommand},
    settings::{self, FontOption, Settings, ShellOption},
    ClipboardAction, UserEvent,
};

#[derive(Clone, Copy)]
pub enum Action {
    Settings,
    NewTab,
    SplitColumns,
    SplitRows,
    NextTab,
    PreviousTab,
    NextPane,
    ClosePane,
    Find,
    FindNext,
    FindPrevious,
    PreviousPrompt,
    NextPrompt,
    Clipboard(ClipboardAction),
    SelectAll,
    CopyVisible,
    Float,
    Minimize,
    Fullscreen,
    Close,
    Scroll(ScrollCommand),
    Window(WindowCommand),
    Theme(usize),
    Font(usize),
    Shell(usize),
    Zoom(i32),
    Size(u32),
    Height(u32),
    History(usize),
    Speed(u32),
    ScrollInput,
    ScrollOutput,
    Scrollbar,
    Dimensions(u32, u32),
    WidthStep(i32),
    HeightStep(i32),
    ResetDimensions,
}

use Action::{
    Clipboard, Close, CopyVisible, Dimensions, Float, Font, Fullscreen, Height, HeightStep,
    History, Minimize, ResetDimensions, Scroll, ScrollInput, ScrollOutput, Scrollbar, SelectAll,
    Shell, Size, Speed, Theme, WidthStep, Window, Zoom,
};

struct Handler {
    action: Action,
    proxy: EventLoopProxy<UserEvent>,
}

define_class!(
    // SAFETY: The target is only accessed by AppKit on the main thread.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FerriteMenuTarget"]
    #[ivars = Handler]
    struct Target;

    impl Target {
        #[unsafe(method(ferriteTab:))]
        fn tab(&self, sender: &NSSegmentedControl) {
            if let Ok(index) = usize::try_from(sender.selectedSegment()) {
                let _ = self.ivars().proxy.send_event(UserEvent::SelectTab(index));
            }
        }

        #[unsafe(method(ferriteCommand:))]
        fn dispatch(&self, _sender: &NSMenuItem) {
            let handler = self.ivars();
            let _ = handler.proxy.send_event(UserEvent::Menu(handler.action));
        }
    }
);

pub struct Menus {
    // NSMenuItem holds a weak reference to its target.
    entries: Vec<(Retained<NSMenuItem>, Retained<Target>)>,
    preferences: Retained<NSMenu>,
    proxy: EventLoopProxy<UserEvent>,
    mtm: MainThreadMarker,
    tabs: Retained<NSSegmentedControl>,
    accessory: Retained<NSTitlebarAccessoryViewController>,
    tab_labels: Vec<String>,
    tab_width: f64,
    selected_tab: Option<usize>,
    _tab_target: Retained<Target>,
}

fn submenu(parent: &NSMenu, name: &str) -> Retained<NSMenu> {
    let mtm = parent.mtm();
    let title = NSString::from_str(name);
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &title);
    let item = NSMenuItem::new(mtm);
    item.setTitle(&title);
    item.setSubmenu(Some(&menu));
    parent.addItem(&item);
    menu
}

impl Menus {
    fn add(&mut self, menu: &NSMenu, title: &str, key: &str, action: Action) {
        let target = Target::alloc(self.mtm).set_ivars(Handler {
            action,
            proxy: self.proxy.clone(),
        });
        // SAFETY: NSObject's initializer takes no arguments. The selector below
        // matches Target::dispatch and AppKit sends the originating menu item.
        let target: Retained<Target> = unsafe { msg_send![super(target), init] };
        let item = unsafe {
            let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(self.mtm),
                &NSString::from_str(title),
                Some(sel!(ferriteCommand:)),
                &NSString::from_str(key),
            );
            item.setTarget(Some(&target));
            item
        };
        if matches!(action, Action::Settings) {
            // Place Settings after winit's About item and separator.
            menu.insertItem_atIndex(&item, 2);
            menu.insertItem_atIndex(&NSMenuItem::separatorItem(self.mtm), 3);
        } else {
            menu.addItem(&item);
        }
        self.entries.push((item, target));
    }

    pub fn install(
        proxy: EventLoopProxy<UserEvent>,
        fonts: &[FontOption],
        shells: &[ShellOption],
        app_window: &AppWindow,
    ) -> Self {
        let mtm = MainThreadMarker::new().expect("AppKit main thread");
        let bar = NSApplication::sharedApplication(mtm)
            .mainMenu()
            .expect("winit menu bar");
        let app = bar
            .itemAtIndex(0)
            .and_then(|item| item.submenu())
            .expect("application menu");
        let edit = submenu(&bar, "Edit");
        let view = submenu(&bar, "View");
        let prefs = submenu(&bar, "Settings");
        let window = submenu(&bar, "Window");
        let target = Target::alloc(mtm).set_ivars(Handler {
            action: Action::NewTab,
            proxy: proxy.clone(),
        });
        // SAFETY: NSObject initializes the target, and the control sends its
        // own NSSegmentedControl instance to ferriteTab:.
        let target: Retained<Target> = unsafe { msg_send![super(target), init] };
        let tabs = NSSegmentedControl::new(mtm);
        tabs.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(320.0, 28.0),
        ));
        tabs.setTrackingMode(NSSegmentSwitchTracking::SelectOne);
        unsafe {
            tabs.setTarget(Some(&target));
            tabs.setAction(Some(sel!(ferriteTab:)));
        }
        let accessory = NSTitlebarAccessoryViewController::new(mtm);
        accessory.setLayoutAttribute(NSLayoutAttribute::Bottom);
        accessory.setView(&tabs);
        accessory.setHidden(true);
        if let Ok(handle) = app_window.window_handle() {
            if let RawWindowHandle::AppKit(handle) = handle.as_raw() {
                // SAFETY: This NSView belongs to the borrowed winit window.
                let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
                if let Some(window) = view.window() {
                    window.addTitlebarAccessoryViewController(&accessory);
                }
            }
        }
        let mut menus = Self {
            entries: Vec::new(),
            preferences: prefs.clone(),
            proxy,
            mtm,
            tabs,
            accessory,
            tab_labels: Vec::new(),
            tab_width: 0.0,
            selected_tab: None,
            _tab_target: target,
        };
        let separator = || NSMenuItem::separatorItem(mtm);
        menus.add(&app, "Settings…", ",", Action::Settings);
        menus.add(&window, "New Tab", "t", Action::NewTab);
        menus.add(&window, "Split Right", "d", Action::SplitColumns);
        menus.add(&window, "Split Down", "D", Action::SplitRows);
        menus.add(&window, "Next Tab", "}", Action::NextTab);
        menus.add(&window, "Previous Tab", "{", Action::PreviousTab);
        menus.add(&window, "Focus Next Pane", "]", Action::NextPane);
        window.addItem(&separator());
        menus.add(&edit, "Find…", "f", Action::Find);
        menus.add(&edit, "Find Next", "g", Action::FindNext);
        menus.add(&edit, "Find Previous", "G", Action::FindPrevious);
        edit.addItem(&separator());
        menus.add(&view, "Previous Prompt", "", Action::PreviousPrompt);
        menus.add(&view, "Next Prompt", "", Action::NextPrompt);
        view.addItem(&separator());
        menus.add(&edit, "Copy", "c", Clipboard(ClipboardAction::Copy));
        menus.add(&edit, "Copy Visible Text", "C", CopyVisible);
        menus.add(&edit, "Paste", "v", Clipboard(ClipboardAction::Paste));
        edit.addItem(&separator());
        menus.add(&edit, "Select All", "a", SelectAll);
        menus.add(
            &edit,
            "Clear Scrollback",
            "k",
            Scroll(ScrollCommand::ClearScrollback),
        );

        menus.add(&view, "Increase Font Size", "=", Zoom(2));
        menus.add(&view, "Decrease Font Size", "-", Zoom(-2));
        menus.add(&view, "Actual Size", "0", Zoom(0));
        view.addItem(&separator());
        menus.add(&view, "Show Scrollbar", "", Scrollbar);
        menus.add(
            &view,
            "Scroll to Top",
            "",
            Scroll(ScrollCommand::ScrollToTop),
        );
        menus.add(
            &view,
            "Scroll to Bottom",
            "",
            Scroll(ScrollCommand::ScrollToBottom),
        );
        view.addItem(&separator());
        menus.add(&view, "Toggle Full Screen", "F", Fullscreen);

        let themes = submenu(&prefs, "Theme");
        for (index, theme) in settings::THEMES.iter().enumerate() {
            menus.add(&themes, theme.name, "", Theme(index));
        }
        let font = submenu(&prefs, "Font");
        for (index, option) in fonts.iter().enumerate() {
            menus.add(&font, &option.name, "", Font(index));
        }
        let sizes = submenu(&prefs, "Font Size");
        for size in settings::MIN_FONT_SIZE..=settings::MAX_FONT_SIZE {
            menus.add(&sizes, &size.to_string(), "", Size(size));
        }
        let heights = submenu(&prefs, "Line Height");
        for &height in settings::LINE_HEIGHT_PRESETS {
            menus.add(&heights, &format!("{height}%"), "", Height(height));
        }
        prefs.addItem(&separator());
        let scrolling = submenu(&prefs, "Scrolling");
        let limits = submenu(&scrolling, "Scrollback Limit");
        for &limit in settings::SCROLLBACK_PRESETS {
            menus.add(&limits, &format!("{limit} lines"), "", History(limit));
        }
        let speed = submenu(&scrolling, "Scroll Speed");
        for value in settings::MIN_SCROLL_SPEED..=settings::MAX_SCROLL_SPEED {
            menus.add(&speed, &value.to_string(), "", Speed(value));
        }
        scrolling.addItem(&separator());
        menus.add(&scrolling, "Scroll to Bottom on Input", "", ScrollInput);
        menus.add(&scrolling, "Scroll to Bottom on Output", "", ScrollOutput);
        let dimensions = submenu(&prefs, "Default Window Size");
        for &(width, height) in settings::WINDOW_SIZE_PRESETS {
            menus.add(
                &dimensions,
                &format!("{width} × {height}"),
                "",
                Dimensions(width, height),
            );
        }
        dimensions.addItem(&separator());
        menus.add(&dimensions, "Wider", "", WidthStep(40));
        menus.add(&dimensions, "Narrower", "", WidthStep(-40));
        menus.add(&dimensions, "Taller", "", HeightStep(40));
        menus.add(&dimensions, "Shorter", "", HeightStep(-40));
        menus.add(
            &dimensions,
            "Use Current Size",
            "",
            Window(WindowCommand::UseCurrentSize),
        );
        menus.add(&dimensions, "Restore Factory Size", "", ResetDimensions);
        let shell = submenu(&prefs, "Default Shell");
        for (index, option) in shells.iter().enumerate() {
            menus.add(&shell, &option.name, "", Shell(index));
        }
        menus.add(&window, "Minimize", "m", Minimize);
        menus.add(&window, "Keep on Top", "", Float);
        menus.add(
            &window,
            "Resize to Default",
            "",
            Window(WindowCommand::ResizeToDefault),
        );
        window.addItem(&separator());
        menus.add(&window, "Close Pane", "w", Action::ClosePane);
        menus.add(&window, "Close Window", "W", Close);
        menus
    }

    pub fn sync_tabs(&mut self, labels: Vec<String>, active: usize, width: f64) {
        let count = labels.len();
        let changed = labels != self.tab_labels;
        if changed {
            self.tabs.setSegmentCount(count as isize);
            for (index, label) in labels.iter().enumerate() {
                self.tabs
                    .setLabel_forSegment(&NSString::from_str(label), index as isize);
            }
            self.tab_labels = labels;
            self.accessory.setHidden(count <= 1);
        }
        if count > 1 && (changed || (width - self.tab_width).abs() >= 1.0) {
            self.tab_width = width;
            let segment = (width / count as f64).clamp(1.0, 200.0);
            for index in 0..count {
                self.tabs.setWidth_forSegment(segment, index as isize);
            }
        }
        if changed
            || self.selected_tab != Some(active)
            || self.tabs.selectedSegment() != active as isize
        {
            self.selected_tab = Some(active);
            self.tabs.setSelectedSegment(active as isize);
        }
    }

    pub fn show_settings(&self, window: &AppWindow) {
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return;
        };
        // SAFETY: The borrowed winit window owns this view on the main thread.
        let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
        let y = if view.isFlipped() {
            12.0
        } else {
            view.bounds().size.height - 12.0
        };
        self.preferences.popUpMenuPositioningItem_atLocation_inView(
            None,
            NSPoint::new(12.0, y),
            Some(view),
        );
    }

    pub fn sync(&self, s: &Settings, fonts: &[FontOption], shells: &[ShellOption], floating: bool) {
        for (item, target) in &self.entries {
            let checked = match target.ivars().action {
                Theme(index) => s.theme_index == index,
                Font(index) => s.font_family == fonts[index].name,
                Shell(index) => s.default_shell == shells[index].path,
                Size(size) => s.font_size == size,
                Height(height) => s.line_height_percent == height,
                History(limit) => s.scrollback_limit == limit,
                Speed(value) => s.scroll_speed == value,
                ScrollInput => s.scroll_on_input,
                ScrollOutput => s.scroll_on_output,
                Scrollbar => s.show_scrollbar,
                Dimensions(w, h) => (s.window_width, s.window_height) == (w, h),
                Float => floating,
                _ => continue,
            };
            item.setState(checked.into());
        }
    }
}

pub fn find_prompt(current: &str) -> Option<String> {
    let mtm = MainThreadMarker::new().expect("AppKit main thread");
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str("Find in Terminal"));
    alert.addButtonWithTitle(&NSString::from_str("Find"));
    alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    let field = NSTextField::textFieldWithString(&NSString::from_str(current), mtm);
    field.setFrame(NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(300.0, 25.0),
    ));
    alert.setAccessoryView(Some(&field));
    alert.window().setInitialFirstResponder(Some(&field));
    (alert.runModal() == 1000).then(|| field.stringValue().to_string())
}

pub fn no_matches() {
    let mtm = MainThreadMarker::new().expect("AppKit main thread");
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str("No matches in this pane"));
    alert.runModal();
}

impl Action {
    pub fn apply(
        self,
        s: &mut Settings,
        fonts: &[FontOption],
        shells: &[ShellOption],
    ) -> PaletteOutcome {
        let mut outcome = PaletteOutcome::default();
        match self {
            Theme(index) => s.theme_index = index,
            Font(index) => s.font_family.clone_from(&fonts[index].name),
            Shell(index) => s.set_default_shell(shells[index].path.clone()),
            Zoom(0) => s.reset_font_size(),
            Zoom(delta) => s.step_font_size(delta),
            Size(size) => s.font_size = size,
            Height(height) => s.line_height_percent = height,
            History(limit) => s.scrollback_limit = limit,
            Speed(value) => s.scroll_speed = value,
            ScrollInput => s.scroll_on_input = !s.scroll_on_input,
            ScrollOutput => s.scroll_on_output = !s.scroll_on_output,
            Scrollbar => s.show_scrollbar = !s.show_scrollbar,
            Dimensions(w, h) => s.set_window_size(w, h),
            WidthStep(delta) => s.step_window_width(delta),
            HeightStep(delta) => s.step_window_height(delta),
            ResetDimensions => s.reset_window_size(),
            Scroll(command) => {
                outcome.scroll_command = Some(command);
                return outcome;
            }
            Window(command) => {
                outcome.window_command = Some(command);
                return outcome;
            }
            _ => unreachable!("handled by the window event loop"),
        }
        outcome.settings_changed = true;
        outcome.save_settings = true;
        outcome
    }
}
