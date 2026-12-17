#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod menu;
mod palette;
mod pty;
mod render;
mod selection;
mod settings;
mod surface;
mod terminal;
mod update;
mod window_chrome;
mod workspace;

const TERMINAL_DOUBLE_CLICK_MS: u64 = 450;
const SELECTION_SCROLL_INTERVAL: Duration = Duration::from_millis(50);
const MACOS: bool = cfg!(target_os = "macos");
const APP_SHORTCUT_MODIFIER: ModifiersState = if cfg!(target_os = "macos") {
    ModifiersState::SUPER
} else {
    ModifiersState::CONTROL
};

use std::error::Error;
use std::sync::Arc;
use std::time::{Duration, Instant};

use palette::{CommandPalette, PaletteOutcome, ScrollCommand, UpdateDialog, WindowCommand};
use pty::{PtySession, UserEvent};
use render::{FrameContext, Renderer};
use selection::{CellPosition, TextSelection};
use settings::{discover_fonts, discover_shells, FontOption, Settings};
use surface::WindowSurface;
use terminal::Terminal;
use window_chrome::{
    scrollbar_rect, terminal_cell, ChromeButton, HitTarget, ScrollbarRect, WindowChrome,
    TRANSPARENT,
};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize, Size};
use winit::event::{ElementState, Event, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoopBuilder};
use winit::keyboard::{Key, ModifiersState, NamedKey};
#[cfg(target_os = "macos")]
use winit::platform::macos::WindowBuilderExtMacOS;
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
#[cfg(target_os = "linux")]
use winit::platform::{wayland::WindowBuilderExtWayland, x11::WindowBuilderExtX11};
use winit::window::{CursorIcon, Fullscreen, Icon, WindowBuilder};

fn main() -> Result<(), Box<dyn Error>> {
    let fonts = discover_fonts();
    let mut settings = Settings::load(&fonts);

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build()?;
    let app_icon = Icon::from_rgba(include_bytes!("../assets/app-icon.rgba").to_vec(), 256, 256)?;
    let window_builder = WindowBuilder::new()
        .with_title("Ferrite")
        .with_window_icon(Some(app_icon))
        .with_decorations(MACOS)
        .with_transparent(!MACOS && TRANSPARENT)
        .with_inner_size(configured_window_size(&settings));
    #[cfg(target_os = "macos")]
    let window_builder = window_builder
        .with_titlebar_transparent(true)
        .with_min_inner_size(LogicalSize::new(
            settings::MIN_WINDOW_WIDTH,
            settings::MIN_WINDOW_HEIGHT,
        ));
    #[cfg(target_os = "linux")]
    // Wayland associates running windows with their desktop entry by app ID.
    let window_builder = WindowBuilderExtX11::with_name(
        WindowBuilderExtWayland::with_name(window_builder, "ferrite", "Ferrite"),
        "Ferrite",
        "ferrite",
    );
    let window = Arc::new(window_builder.build(&event_loop)?);
    #[cfg(target_os = "macos")]
    macos::apply_window_theme(&window, settings.theme());

    let mut surface = WindowSurface::new(window.clone())?;

    let mut renderer = Renderer::new();
    let scale_factor = display_scale(&window);
    renderer.apply_font_settings(&settings, &fonts, scale_factor);

    let mut chrome = WindowChrome::new(Instant::now(), MACOS);
    let shells = discover_shells();
    #[cfg(target_os = "macos")]
    let mut menus: Option<menu::Menus> = None;
    #[cfg(target_os = "macos")]
    let mut floating = false;
    #[cfg(target_os = "macos")]
    let mut palette = CommandPalette::with_shells(Vec::new());
    #[cfg(not(target_os = "macos"))]
    let mut palette = CommandPalette::with_shells(shells);
    let proxy = event_loop.create_proxy();
    let initial_size = window.inner_size();
    palette.set_viewport(initial_size, scale_factor);
    let mut workspace =
        workspace::Workspace::new(proxy.clone(), &settings, initial_size, renderer.cell_size())?;
    let mut pointer = None;
    let mut window_title = String::from("Ferrite");
    #[cfg(target_os = "macos")]
    let mut search = String::new();
    #[cfg(target_os = "macos")]
    let mut search_result = None;
    update::check(proxy.clone());
    let mut pending_update = None;
    let mut modifiers = ModifiersState::empty();
    let mut mouse_buttons = MouseButtons::default();
    let mut clipboard = arboard::Clipboard::new().ok();
    let mut last_terminal_click: Option<(Instant, CellPosition)> = None;
    if clipboard.is_none() {
        eprintln!("Could not initialize the system clipboard");
    }
    let mut scroll_accumulator = 0.0_f64;
    let mut scrollbar_drag: Option<f64> = None;
    let mut scrollbar_hovered = false;
    let mut next_animation_frame = None;
    let mut next_selection_scroll = None;
    let mut selection_pointer = None;

    window.request_redraw();
    event_loop.run(move |event, target| {
        let size = window.inner_size();
        let cell = renderer.cell_size();
        match &event {
            Event::UserEvent(UserEvent::Output(id, bytes)) => {
                let Some(pane) = workspace.panes.get_mut(id) else { return };
                let was_alt = pane.terminal.in_alt_screen();
                let replies = pane.terminal.feed(bytes);
                if was_alt != pane.terminal.in_alt_screen() {
                    pane.selection.clear();
                    last_terminal_click = None;
                    #[cfg(target_os = "macos")]
                    if *id == workspace.active { search_result = None; }
                }
                if let Some(directory) = pane.terminal.take_directory().or_else(|| pane.session.working_directory())
                {
                    pane.directory = Some(directory);
                }
                if !replies.is_empty() {
                    if let Err(error) = pane.session.write(&replies) {
                        eprintln!("Could not send terminal reply to PTY: {error}");
                    }
                }
                window.request_redraw();
                return;
            }
            Event::UserEvent(UserEvent::Exited(id)) => {
                workspace.save();
                if workspace.remove(*id) { target.exit(); return; }
            }
            Event::LoopExiting => {
                workspace.save();
                return;
            }
            Event::AboutToWait => {
                workspace.resize(size, cell, &settings);
                workspace.save();
                #[cfg(target_os = "macos")]
                if let Some(bar) = &mut menus {
                    bar.sync_tabs(workspace.labels(), workspace.tab, f64::from(size.width) / display_scale(&window));
                }
                let title = workspace.panes[&workspace.active].directory.as_ref()
                    .map(|path| format!("Ferrite — {}", path.display()));
                let title = title.as_deref().unwrap_or("Ferrite");
                if window_title != title { window.set_title(title); title.clone_into(&mut window_title); }
            }
            Event::WindowEvent { window_id, event: WindowEvent::CursorMoved { position, .. } } if *window_id == window.id() => {
                pointer = Some(*position);
            }
            Event::WindowEvent { window_id, event: WindowEvent::CursorLeft { .. } } if *window_id == window.id() => {
                pointer = None;
            }
            _ => {}
        }
        if matches!(event, Event::UserEvent(UserEvent::Exited(_))) {
            window.request_redraw();
        }
        let old_active = workspace.active;
        let mut handled = false;
        #[cfg(target_os = "macos")]
        if let Event::UserEvent(UserEvent::SelectTab(index)) = &event {
            if !palette.is_open() { workspace.select_tab(*index); }
            handled = true;
        }
        #[cfg(target_os = "macos")]
        if let Event::UserEvent(UserEvent::Menu(action)) = &event {
            use menu::Action;
            if !palette.is_open() {
                let split = match action {
                    Action::SplitColumns => Some(workspace::Axis::Columns),
                    Action::SplitRows => Some(workspace::Axis::Rows),
                    _ => None,
                };
                match action {
                    Action::NewTab | Action::SplitColumns | Action::SplitRows => {
                        if let Err(error) = workspace.add(split, &settings, size, cell) {
                            eprintln!("Could not start shell: {error}");
                        }
                        handled = true;
                    }
                    Action::NextTab | Action::PreviousTab => {
                        workspace.cycle_tab(if matches!(action, Action::NextTab) { 1 } else { -1 });
                        handled = true;
                    }
                    Action::NextPane => {
                        let layout = workspace.layout(size, cell);
                        let index = layout.iter().position(|(id, _)| *id == workspace.active).unwrap();
                        workspace.focus(layout[(index + 1) % layout.len()].0);
                        handled = true;
                    }
                    Action::ClosePane => {
                        workspace.save();
                        if workspace.remove(workspace.active) { target.exit(); return; }
                        handled = true;
                    }
                    _ => {}
                }
            } else if matches!(action, Action::ClosePane) {
                target.exit();
                return;
            }
        }
        if let Event::WindowEvent { window_id, event: WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } } = &event {
            if *window_id == window.id() && !palette.is_open() {
                if let Some(point) = pointer {
                    if let Some((id, _)) = workspace.layout(size, cell).into_iter().find(|(_, rect)| rect.contains(point)) {
                        workspace.focus(id);
                    }
                }
            }
        }
        if workspace.active != old_active || handled {
            if let Some(pane) = workspace.panes.get_mut(&old_active) { pane.selection.finish(); }
            mouse_buttons = MouseButtons::default();
            last_terminal_click = None;
            selection_pointer = None;
            scrollbar_drag = None;
            scroll_accumulator = 0.0;
            chrome.cursor_left(Instant::now());
            #[cfg(target_os = "macos")]
            { search_result = None; }
            workspace.resize(size, cell, &settings);
            workspace.save();
            window.request_redraw();
            if handled { return; }
            if let Some(point) = pointer {
                let rect = workspace.layout(size, cell).into_iter().find(|(id, _)| *id == workspace.active).unwrap().1;
                chrome.cursor_moved(rect.local(point), rect.size(), Instant::now());
            }
        }
        let layout = workspace.layout(size, cell);
        let pane_size = layout.iter().find(|(id, _)| *id == workspace.active).unwrap().1.size();
        let active = workspace.active;
        // Keep compositing independent from the mutable input borrow.
        if matches!(&event, Event::WindowEvent { window_id, event: WindowEvent::RedrawRequested } if *window_id == window.id()) {
            let ctx = |id| {
                let pane = &workspace.panes[&id];
                FrameContext {
                    terminal: &pane.terminal,
                    size,
                    chrome: &chrome,
                    now: Instant::now(),
                    maximized: window.is_maximized(),
                    corner_radius: if !MACOS && !window.is_maximized() && window.fullscreen().is_none() { settings.corner_radius } else { 0 },
                    settings: &settings,
                    fonts: &fonts,
                    palette: &palette,
                    selection: {
                        let selection = pane.selection.range();
                        #[cfg(target_os = "macos")]
                        let selection = selection.or(search_result.filter(|_| id == active));
                        selection.and_then(|range| pane.terminal.visible_selection(range))
                    },
                    scrollbar_active: id == active && !palette.is_open() && (scrollbar_hovered || scrollbar_drag.is_some()),
                }
            };
            let result = if layout.len() == 1 {
                renderer.draw(&mut surface, &ctx(active))
            } else {
                let frames: Vec<_> = layout.iter().map(|(id, rect)| (*rect, ctx(*id), *id == active)).collect();
                renderer.draw_workspace(&mut surface, size, &frames)
            };
            if let Err(error) = result { eprintln!("Could not render terminal: {error}"); target.exit(); }
            return;
        }
        let pane_rect = layout.iter().find(|(id, _)| *id == active).unwrap().1;
        let workspace::Pane { terminal, session, selection, directory } = workspace.panes.get_mut(&active).unwrap();
        match event {
        #[cfg(target_os = "macos")]
        Event::NewEvents(winit::event::StartCause::Init) => {
            let bar = menu::Menus::install(proxy.clone(), &fonts, &shells, &window);
            bar.sync(&settings, &fonts, &shells, floating);
            menus = Some(bar);
        }
        #[cfg(target_os = "macos")]
        Event::UserEvent(UserEvent::Menu(action)) => {
            use menu::Action;
            let Some(bar) = &menus else { return };
            match action {
                Action::Close => target.exit(),
                Action::Minimize => window.set_minimized(true),
                _ if palette.update_dialog().is_some() => return,
                Action::Settings => bar.show_settings(&window),
                Action::Float => {
                    use winit::window::WindowLevel;
                    floating = !floating;
                    window.set_window_level(if floating {
                        WindowLevel::AlwaysOnTop
                    } else {
                        WindowLevel::Normal
                    });
                }
                Action::Fullscreen => {
                    window.set_fullscreen(
                        window
                            .fullscreen()
                            .is_none()
                            .then_some(Fullscreen::Borderless(None)),
                    );
                }
                Action::Clipboard(command) => {
                    if apply_clipboard_action(
                        command,
                        clipboard.as_mut(),
                        terminal,
                        selection,
                        session,
                        settings.scroll_on_input,
                    ) {
                        window.request_redraw();
                    }
                }
                Action::Find | Action::FindNext | Action::FindPrevious => {
                    if matches!(action, Action::Find) || search.is_empty() {
                        let Some(query) = menu::find_prompt(&search) else { return };
                        search = query;
                        search_result = None;
                    }
                    let result = terminal.find(&search, search_result, matches!(action, Action::FindPrevious));
                    search_result = result.map(|(range, _, _)| range);
                    selection.clear();
                    window.request_redraw();
                    if search_result.is_none() && !search.is_empty() { menu::no_matches(); }
                }
                Action::PreviousPrompt | Action::NextPrompt => {
                    terminal.jump_to_prompt(matches!(action, Action::PreviousPrompt));
                    window.request_redraw();
                }
                Action::SelectAll => {
                    selection.select(terminal.all_text_range());
                    window.request_redraw();
                }
                Action::CopyVisible => {
                    if let Some(clipboard) = &mut clipboard {
                        if let Err(error) = clipboard.set_text(terminal.visible_text()) {
                            eprintln!("Could not copy viewport: {error}");
                        }
                    }
                }
                Action::Scroll(_) if terminal.in_alt_screen() => return,
                command => {
                    if matches!(command, Action::Scroll(ScrollCommand::ClearScrollback)) {
                        selection.clear();
                        search_result = None;
                    }
                    let outcome = command.apply(&mut settings, &fonts, &shells);
                    apply_palette_outcome(
                        outcome,
                        &mut settings,
                        &fonts,
                        &mut renderer,
                        terminal,
                        &window,
                    );
                }
            }
            bar.sync(&settings, &fonts, &shells, floating);
        }
        Event::AboutToWait => {
            let now = Instant::now();
            if !palette.is_open()
                && !mouse_buttons.any()
                && !selection.is_dragging()
                && scrollbar_drag.is_none()
            {
                if let Some(dialog) = pending_update.take() {
                    palette.show_update(dialog);
                    scrollbar_hovered = false;
                    window.request_redraw();
                }
            }
            if next_animation_frame.is_some_and(|deadline| now >= deadline) {
                next_animation_frame = None;
                window.request_redraw();
            }
            if chrome.is_animating(now) || palette.is_backdrop_animating(now) {
                next_animation_frame.get_or_insert(now + Duration::from_millis(16));
            }
            let scroll = selection_pointer
                .filter(|_| selection.is_dragging() && !palette.is_open())
                .and_then(|position: PhysicalPosition<f64>| {
                    let delta = selection_scroll_delta(position.y, renderer.cell_size(), terminal);
                    (delta != 0).then_some((position, delta))
                });
            if let Some((position, delta)) = scroll {
                let deadline = next_selection_scroll.get_or_insert(now + SELECTION_SCROLL_INTERVAL);
                if now >= *deadline {
                    terminal.scroll_lines(delta);
                    selection.extend(terminal.buffer_position(clamped_selection_cell(
                        position,
                        renderer.cell_size(),
                        terminal,
                    )));
                    last_terminal_click = None;
                    *deadline = now + SELECTION_SCROLL_INTERVAL;
                    window.request_redraw();
                }
            } else {
                next_selection_scroll = None;
            }
            target.set_control_flow(
                next_animation_frame
                    .into_iter()
                    .chain(next_selection_scroll)
                    .min()
                    .map_or(ControlFlow::Wait, ControlFlow::WaitUntil),
            );
        }
        Event::UserEvent(UserEvent::UpdateAvailable(version)) => {
            pending_update = Some(UpdateDialog::Available(version));
        }
        Event::UserEvent(UserEvent::UpdateFinished(success)) => {
            pending_update = Some(UpdateDialog::Finished(success));
        }
        Event::UserEvent(UserEvent::Exited(_)) => window.request_redraw(),
        Event::WindowEvent { window_id, event } if window_id == window.id() => match event {
            WindowEvent::CloseRequested => target.exit(),
            WindowEvent::Focused(false) => {
                selection.finish();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } if MACOS => {
                let size = pane_size;
                palette.set_viewport(size, scale_factor);
                renderer.apply_font_settings(&settings, &fonts, scale_factor);

                selection.clear();
                window.request_redraw();
            }
            WindowEvent::Resized(_size) => {
                if size.width > 0 && size.height > 0 {
                    palette.set_viewport(pane_size, display_scale(&window));

                    selection.clear();
                    last_terminal_click = None;
                    window.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let position = pane_rect.local(position);
                let size = pane_size;
                let cell_width = renderer.cell_size().0;
                if !palette.is_open() {
                    if let Some(grab_offset) = scrollbar_drag {
                        if let Some(sb) = current_scrollbar(size, cell_width, terminal, &settings)
                        {
                            let center_y =
                                position.y - grab_offset + f64::from(sb.thumb_height) * 0.5;
                            let offset =
                                sb.offset_for_pointer_y(center_y, terminal.scrollback_len());
                            terminal.set_scroll_offset(offset);
                        }
                        window.set_cursor_icon(CursorIcon::Default);
                        window.request_redraw();
                        return;
                    }
                }
                if selection.is_dragging() && !palette.is_open() {
                    selection_pointer = Some(position);
                    selection.extend(terminal.buffer_position(clamped_selection_cell(
                        position,
                        renderer.cell_size(),
                        terminal,
                    )));
                    if selection.has_moved() {
                        last_terminal_click = None;
                    }
                }

                let now = Instant::now();
                chrome.cursor_moved(position, size, now);
                let modes = terminal.mouse_modes();
                let target_hit = chrome.hit_target(size, cell_width, now);

                if palette.is_open() {
                    scrollbar_hovered = false;
                    if palette.update_dialog().is_some() {
                        palette.update_pointer(position, size, false);
                    } else {
                        palette.handle_pointer_move(position, size, &settings, &fonts);
                    }
                    window.set_cursor_icon(if target_hit == HitTarget::Content {
                        CursorIcon::Default
                    } else {
                        chrome.cursor_icon(size, cell_width, now)
                    });
                    window.request_redraw();
                    return;
                }

                scrollbar_hovered = target_hit == HitTarget::Content
                    && current_scrollbar(size, cell_width, terminal, &settings)
                        .is_some_and(|sb| sb.contains_track(position));
                window.set_cursor_icon(if scrollbar_hovered {
                    CursorIcon::Default
                } else {
                    chrome.cursor_icon(size, cell_width, now)
                });
                window.request_redraw();

                if !selection.is_dragging()
                    && target_hit == HitTarget::Content
                    && !scrollbar_hovered
                    && modes.reports_motion(mouse_buttons.any())
                {
                    if let Some(bytes) = mouse_report(
                        terminal,
                        modes,
                        MouseReport {
                            button_code: mouse_buttons.motion_code(),
                            released: false,
                            motion: true,
                        },
                        position,
                        renderer.cell_size(),
                        modifiers,
                    ) {
                        let _ = session.write(&bytes);
                    }
                }
            }
            WindowEvent::CursorLeft { .. } => {
                scrollbar_hovered = false;
                chrome.cursor_left(Instant::now());
                window.set_cursor_icon(CursorIcon::Default);
                window.request_redraw();
            }
            WindowEvent::ModifiersChanged(new_modifiers) => {
                modifiers = new_modifiers.state();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let now = Instant::now();
                let size = pane_size;
                let cell_width = renderer.cell_size().0;
                let modes = terminal.mouse_modes();
                let target_hit = chrome.hit_target(size, cell_width, now);
                if MACOS && button == MouseButton::Left && state == ElementState::Pressed
                    && modifiers == ModifiersState::SUPER && !palette.is_open()
                {
                    if let Some(target) = chrome.pointer()
                        .and_then(|point| terminal_selection_cell(point, cell, terminal))
                        .and_then(|cell| terminal.open_target(cell, directory.as_deref()))
                    {
                        if let Err(error) = std::process::Command::new("/usr/bin/open").arg(target).spawn() {
                            eprintln!("Could not open link: {error}");
                        }
                        return;
                    }
                }

                if button == MouseButton::Left && state == ElementState::Pressed {
                    match target_hit {
                        HitTarget::Resize(direction) => {
                            if let Err(error) = window.drag_resize_window(direction) {
                                eprintln!("Could not start window resize: {error}");
                            }
                            return;
                        }
                        HitTarget::Button(ChromeButton::Minimize) => {
                            window.set_minimized(true);
                            return;
                        }
                        HitTarget::Button(ChromeButton::Maximize) => {
                            window.set_maximized(!window.is_maximized());
                            return;
                        }
                        HitTarget::Button(ChromeButton::Close) => {
                            target.exit();
                            return;
                        }
                        HitTarget::Drag => {
                            if chrome.drag_click_is_double(now) {
                                window.set_maximized(!window.is_maximized());
                            } else if let Err(error) = window.drag_window() {
                                eprintln!("Could not move window: {error}");
                            }
                            return;
                        }
                        HitTarget::Content => {
                            if palette.is_open() {
                                if let Some(position) = chrome.pointer() {
                                    if palette.update_dialog().is_some() {
                                        if let Some(version) =
                                            palette.update_pointer(position, size, true)
                                        {
                                            update::install(version, proxy.clone());
                                        }
                                        window.request_redraw();
                                        return;
                                    }
                                    let outcome =
                                        palette.handle_click(position, size, &mut settings, &fonts);
                                    apply_palette_outcome(
                                        outcome,
                                        &mut settings,
                                        &fonts,
                                        &mut renderer,
                                        terminal,
                                        &window,
                                    );
                                }
                                return;
                            }
                            if let (Some(position), Some(sb)) = (
                                chrome.pointer(),
                                current_scrollbar(size, cell_width, terminal, &settings),
                            ) {
                                if sb.contains_track(position) {
                                    if sb.contains_thumb(position) {
                                        scrollbar_drag = Some(position.y - f64::from(sb.thumb_y));
                                    } else {
                                        let offset = sb.offset_for_pointer_y(
                                            position.y,
                                            terminal.scrollback_len(),
                                        );
                                        terminal.set_scroll_offset(offset);
                                        scrollbar_drag = Some(f64::from(sb.thumb_height) * 0.5);
                                        window.request_redraw();
                                    }
                                    return;
                                }
                            }
                        }
                    }
                }

                if button == MouseButton::Left && state == ElementState::Released {
                    let was_dragging_scrollbar = scrollbar_drag.is_some();
                    scrollbar_drag = None;
                    if was_dragging_scrollbar {
                        window.request_redraw();
                        return;
                    }
                }

                if state == ElementState::Released && target_hit != HitTarget::Content {
                    mouse_buttons.update(button, state);
                }

                if button == MouseButton::Left
                    && state == ElementState::Released
                    && selection.is_dragging()
                {
                    selection.finish();
                    window.request_redraw();
                    return;
                }

                if palette.is_open() {
                    return;
                }

                if button == MouseButton::Right && target_hit == HitTarget::Content {
                    if state == ElementState::Pressed && scrollbar_drag.is_none() {
                        if let Some(position) = chrome.pointer() {
                            if terminal_selection_cell(position, renderer.cell_size(), terminal)
                                .is_some()
                            {
                                let action = if selection.range().is_some() {
                                    ClipboardAction::Copy
                                } else {
                                    ClipboardAction::Paste
                                };
                                if apply_clipboard_action(
                                    action,
                                    clipboard.as_mut(),
                                    terminal,
                                    selection,
                                    session,
                                    settings.scroll_on_input,
                                ) {
                                    last_terminal_click = None;
                                    window.request_redraw();
                                }
                            }
                        }
                    }
                    return;
                }

                if button == MouseButton::Left
                    && state == ElementState::Pressed
                    && target_hit == HitTarget::Content
                    && scrollbar_drag.is_none()
                    && (!modes.enabled() || modifiers.shift_key())
                {
                    if let Some(position) = chrome.pointer() {
                        if let Some(cell) =
                            terminal_selection_cell(position, renderer.cell_size(), terminal)
                        {
                            let is_double_click = last_terminal_click.take().is_some_and(
                                |(previous_time, previous_cell)| {
                                    previous_cell == cell
                                        && now.duration_since(previous_time)
                                            <= Duration::from_millis(TERMINAL_DOUBLE_CLICK_MS)
                                },
                            );
                            if is_double_click {
                                if let Some(word) = terminal.word_range_at(cell) {
                                    selection.select(word);
                                    window.request_redraw();
                                    return;
                                }
                            }
                            last_terminal_click = Some((now, cell));
                            selection_pointer = None;
                            selection.begin(terminal.buffer_position(cell));
                            window.request_redraw();
                            return;
                        }
                    }
                }

                if target_hit == HitTarget::Content && scrollbar_drag.is_none() {
                    if let Some(code) = mouse_button_code(button) {
                        mouse_buttons.update(button, state);
                        if let Some(position) = chrome.pointer() {
                            if let Some(bytes) = mouse_report(
                                terminal,
                                modes,
                                MouseReport {
                                    button_code: code,
                                    released: state == ElementState::Released,
                                    motion: false,
                                },
                                position,
                                renderer.cell_size(),
                                modifiers,
                            ) {
                                let _ = session.write(&bytes);
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if palette.update_dialog().is_some() {
                    return;
                }
                if palette.is_open() {
                    let delta_lines = match delta {
                        MouseScrollDelta::LineDelta(_, y) if y > 0.0 => y.ceil() as isize,
                        MouseScrollDelta::LineDelta(_, y) if y < 0.0 => y.floor() as isize,
                        MouseScrollDelta::PixelDelta(position) if position.y > 0.0 => 1,
                        MouseScrollDelta::PixelDelta(position) if position.y < 0.0 => -1,
                        _ => 0,
                    };
                    if palette.handle_wheel(delta_lines, pane_size, &settings, &fonts) {
                        window.request_redraw();
                    }
                    return;
                }

                let modes = terminal.mouse_modes();
                if modes.enabled() {
                    if let Some(position) = chrome.pointer() {
                        let code = match delta {
                            MouseScrollDelta::LineDelta(_, y) if y > 0.0 => Some(64),
                            MouseScrollDelta::LineDelta(_, y) if y < 0.0 => Some(65),
                            MouseScrollDelta::PixelDelta(position) if position.y > 0.0 => Some(64),
                            MouseScrollDelta::PixelDelta(position) if position.y < 0.0 => Some(65),
                            _ => None,
                        };
                        if let Some(code) = code {
                            if let Some(bytes) = mouse_report(
                                terminal,
                                modes,
                                MouseReport {
                                    button_code: code,
                                    released: false,
                                    motion: false,
                                },
                                position,
                                renderer.cell_size(),
                                modifiers,
                            ) {
                                let _ = session.write(&bytes);
                            }
                        }
                    }
                } else if !terminal.in_alt_screen() {
                    let (_, cell_height) = renderer.cell_size();
                    let step = match delta {
                        MouseScrollDelta::LineDelta(_, y) => {
                            f64::from(y) * f64::from(settings.scroll_speed)
                        }
                        MouseScrollDelta::PixelDelta(position) => {
                            (position.y / f64::from(cell_height.max(1)))
                                * (f64::from(settings.scroll_speed) / 3.0)
                        }
                    };
                    if step != 0.0 {
                        if scroll_accumulator != 0.0 && scroll_accumulator.signum() != step.signum()
                        {
                            scroll_accumulator = 0.0;
                        }
                        scroll_accumulator += step;
                        let lines = scroll_accumulator.trunc() as isize;
                        if lines != 0 {
                            scroll_accumulator -= lines as f64;
                            terminal.scroll_lines(lines);
                            window.request_redraw();
                        }
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                last_terminal_click = None;
                let key_no_mod = event.key_without_modifiers();
                #[cfg(target_os = "macos")]
                if matches!(event.logical_key, Key::Named(NamedKey::Escape)) && search_result.take().is_some() {
                    window.request_redraw();
                    return;
                }
                if MACOS
                    && modifiers == ModifiersState::SUPER
                    && matches!(&key_no_mod, Key::Character(key) if key.eq_ignore_ascii_case("w"))
                {
                    target.exit();
                } else if MACOS
                    && modifiers == ModifiersState::SUPER
                    && matches!(&key_no_mod, Key::Character(key) if key.eq_ignore_ascii_case("m"))
                {
                    window.set_minimized(true);
                } else if palette.update_dialog().is_some() {
                    if !event.repeat
                        && !modifiers.control_key()
                        && !modifiers.alt_key()
                        && !modifiers.super_key()
                    {
                        if let Some(version) = palette.update_key(&event.logical_key) {
                            update::install(version, proxy.clone());
                        }
                        window.request_redraw();
                    }
                } else if is_fullscreen_shortcut(&key_no_mod, modifiers) {
                    if window.fullscreen().is_some() {
                        window.set_fullscreen(None);
                    } else {
                        window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                    }
                } else if is_command_palette_shortcut(&event.logical_key, &key_no_mod, modifiers) {
                    scrollbar_drag = None;
                    scrollbar_hovered = false;
                    let outcome = palette.toggle(&mut settings);
                    apply_palette_outcome(
                        outcome,
                        &mut settings,
                        &fonts,
                        &mut renderer,
                        terminal,
                        &window,
                    );
                } else if palette.is_open() {
                    let outcome = palette.handle_key(
                        &event.logical_key,
                        event.text.as_deref(),
                        modifiers,
                        &mut settings,
                        &fonts,
                    );
                    apply_palette_outcome(
                        outcome,
                        &mut settings,
                        &fonts,
                        &mut renderer,
                        terminal,
                        &window,
                    );
                } else if let Some(action) =
                    clipboard_shortcut(&event.logical_key, &key_no_mod, modifiers)
                {
                    if !event.repeat
                        && apply_clipboard_action(
                            action,
                            clipboard.as_mut(),
                            terminal,
                            selection,
                            session,
                            settings.scroll_on_input,
                        )
                    {
                        window.request_redraw();
                    }
                } else if let Some(zoom) =
                    font_zoom_shortcut(&event.logical_key, &key_no_mod, modifiers)
                {
                    let prev = settings.font_size;
                    if zoom == 0 {
                        settings.reset_font_size();
                    } else {
                        settings.step_font_size(zoom);
                    }
                    if settings.font_size != prev {
                        #[cfg(target_os = "macos")]
                        if let Some(bar) = &menus {
                            bar.sync(&settings, &fonts, &shells, floating);
                        }
                        apply_palette_outcome(
                            PaletteOutcome {
                                settings_changed: true,
                                save_settings: true,
                                scroll_command: None,
                                window_command: None,
                                needs_redraw: true,
                            },
                            &mut settings,
                            &fonts,
                            &mut renderer,
                            terminal,
                            &window,
                        );
                    }
                } else if let Some(action) = (!terminal.in_alt_screen())
                    .then(|| scroll_shortcut_action(&event.logical_key, modifiers))
                    .flatten()
                {
                    let page = terminal.rows().saturating_sub(1).max(1) as isize;
                    match action {
                        ScrollAction::PageUp => terminal.scroll_lines(page),
                        ScrollAction::PageDown => terminal.scroll_lines(-page),
                        ScrollAction::Top => terminal.scroll_to_top(),
                        ScrollAction::Bottom => terminal.scroll_to_bottom(),
                    }
                    window.request_redraw();
                } else if let Some(bytes) = key_bytes(
                    &event.logical_key,
                    &key_no_mod,
                    event.text.as_deref(),
                    modifiers,
                    terminal.in_alt_screen(),
                ) {
                    if settings.scroll_on_input && terminal.is_scrolled() {
                        terminal.scroll_to_bottom();
                        window.request_redraw();
                    }
                    if let Err(error) = session.write(&bytes) {
                        eprintln!("Could not write to PTY: {error}");
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }})?;

    Ok(())
}

fn display_scale(window: &winit::window::Window) -> f64 {
    if MACOS {
        window.scale_factor()
    } else {
        1.0
    }
}

fn configured_window_size(settings: &Settings) -> Size {
    if MACOS {
        LogicalSize::new(settings.window_width, settings.window_height).into()
    } else {
        PhysicalSize::new(settings.window_width, settings.window_height).into()
    }
}

fn apply_palette_outcome(
    outcome: PaletteOutcome,
    settings: &mut Settings,
    fonts: &[FontOption],
    renderer: &mut Renderer,
    terminal: &mut Terminal,
    window: &winit::window::Window,
) {
    if outcome.settings_changed {
        #[cfg(target_os = "macos")]
        macos::apply_window_theme(window, settings.theme());
        terminal.set_scrollback_limit(settings.scrollback_limit);
        terminal.set_scroll_on_output(settings.scroll_on_output);
        renderer.apply_font_settings(settings, fonts, display_scale(window));
        if outcome.save_settings {
            settings.save();
        }
    }
    if let Some(cmd) = outcome.scroll_command {
        match cmd {
            ScrollCommand::ClearScrollback => terminal.clear_scrollback(),
            ScrollCommand::ScrollToTop => terminal.scroll_to_top(),
            ScrollCommand::ScrollToBottom => terminal.scroll_to_bottom(),
        }
    }
    if let Some(cmd) = outcome.window_command {
        match cmd {
            WindowCommand::UseCurrentSize => {
                let size: LogicalSize<u32> = window.inner_size().to_logical(display_scale(window));
                settings.set_window_size(size.width, size.height);
                settings.save();
            }
            WindowCommand::ResizeToDefault => {
                if !window.is_maximized() && window.fullscreen().is_none() {
                    let _ = window.request_inner_size(configured_window_size(settings));
                }
            }
        }
    }
    if outcome.needs_redraw
        || outcome.settings_changed
        || outcome.scroll_command.is_some()
        || outcome.window_command.is_some()
    {
        window.request_redraw();
    }
}

fn terminal_selection_cell(
    position: PhysicalPosition<f64>,
    cell_size: (u32, u32),
    terminal: &Terminal,
) -> Option<CellPosition> {
    let (col, row) = terminal_cell(position, cell_size)?;
    (col < terminal.cols() && row < terminal.rows()).then_some(CellPosition { col, row })
}

fn clamped_selection_cell(
    position: PhysicalPosition<f64>,
    cell_size: (u32, u32),
    terminal: &Terminal,
) -> CellPosition {
    let cell_width = f64::from(cell_size.0.max(1));
    let cell_height = f64::from(cell_size.1.max(1));
    let col = ((position.x - cell_width) / cell_width).floor() as isize;
    let row = ((position.y - cell_width) / cell_height).floor() as isize;
    CellPosition {
        col: col.clamp(0, terminal.cols().saturating_sub(1) as isize) as usize,
        row: row.clamp(0, terminal.rows().saturating_sub(1) as isize) as usize,
    }
}

fn selection_scroll_delta(y: f64, cell_size: (u32, u32), terminal: &Terminal) -> isize {
    if terminal.in_alt_screen() {
        return 0;
    }
    let top = f64::from(cell_size.0);
    let height = f64::from(cell_size.1);
    let bottom = top + height * terminal.rows() as f64;
    if y < top + height / 2.0 && terminal.scroll_offset() < terminal.scrollback_len() {
        1
    } else if y >= bottom - height / 2.0 && terminal.is_scrolled() {
        -1
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClipboardAction {
    Copy,
    Paste,
}

fn clipboard_shortcut(
    key: &Key,
    key_no_mod: &Key,
    modifiers: ModifiersState,
) -> Option<ClipboardAction> {
    let clipboard_modifier = if MACOS {
        APP_SHORTCUT_MODIFIER
    } else {
        APP_SHORTCUT_MODIFIER | ModifiersState::SHIFT
    };
    if modifiers != clipboard_modifier {
        return None;
    }
    match control_byte(key).or_else(|| control_byte(key_no_mod)) {
        Some(3) => Some(ClipboardAction::Copy),
        Some(22) => Some(ClipboardAction::Paste),
        _ => None,
    }
}

fn apply_clipboard_action(
    action: ClipboardAction,
    clipboard: Option<&mut arboard::Clipboard>,
    terminal: &mut Terminal,
    selection: &mut TextSelection,
    session: &mut PtySession,
    scroll_on_input: bool,
) -> bool {
    let Some(clipboard) = clipboard else {
        return false;
    };
    match action {
        ClipboardAction::Copy => {
            let Some(range) = selection.range() else {
                return false;
            };
            if let Err(error) = clipboard.set_text(terminal.selected_text(range)) {
                eprintln!("Could not copy selection: {error}");
                return false;
            }
            selection.clear();
            true
        }
        ClipboardAction::Paste => {
            let text = match clipboard.get_text() {
                Ok(text) if !text.is_empty() => text,
                Ok(_) | Err(arboard::Error::ContentNotAvailable) => return false,
                Err(error) => {
                    eprintln!("Could not read system clipboard: {error}");
                    return false;
                }
            };
            let bytes = paste_bytes(&text, terminal.bracketed_paste_enabled());
            if let Err(error) = session.write(&bytes) {
                eprintln!("Could not paste from clipboard: {error}");
                return false;
            }
            if scroll_on_input && terminal.is_scrolled() {
                terminal.scroll_to_bottom();
                return true;
            }
            false
        }
    }
}

fn paste_bytes(text: &str, bracketed_paste: bool) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() + if bracketed_paste { 12 } else { 0 });
    if bracketed_paste {
        bytes.extend_from_slice(b"\x1b[200~");
    }
    bytes.extend_from_slice(text.as_bytes());
    if bracketed_paste {
        bytes.extend_from_slice(b"\x1b[201~");
    }
    bytes
}

fn is_command_palette_shortcut(
    logical_key: &Key,
    key_without_modifiers: &Key,
    modifiers: ModifiersState,
) -> bool {
    if MACOS {
        return false;
    }
    if modifiers != APP_SHORTCUT_MODIFIER | ModifiersState::SHIFT {
        return false;
    }
    let matches_p = |key: &Key| matches!(key, Key::Character(value) if value.eq_ignore_ascii_case("p") || value == "\x10");
    matches_p(logical_key) || matches_p(key_without_modifiers)
}

fn font_zoom_shortcut(
    logical_key: &Key,
    key_without_modifiers: &Key,
    modifiers: ModifiersState,
) -> Option<i32> {
    if modifiers.difference(ModifiersState::SHIFT) != APP_SHORTCUT_MODIFIER {
        return None;
    }
    let is_char = |ch: &str| {
        matches!(logical_key, Key::Character(v) if v == ch)
            || matches!(key_without_modifiers, Key::Character(v) if v == ch)
    };
    if is_char("=") || is_char("+") {
        Some(2)
    } else if is_char("-") || is_char("_") {
        Some(-2)
    } else if is_char("0") && !modifiers.shift_key() {
        Some(0)
    } else {
        None
    }
}

fn current_scrollbar(
    size: PhysicalSize<u32>,
    cell_width: u32,
    terminal: &Terminal,
    settings: &Settings,
) -> Option<ScrollbarRect> {
    if !settings.show_scrollbar || terminal.in_alt_screen() {
        return None;
    }
    scrollbar_rect(
        size,
        cell_width,
        terminal.rows(),
        terminal.scrollback_len(),
        terminal.scroll_offset(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ScrollAction {
    PageUp,
    PageDown,
    Top,
    Bottom,
}

fn scroll_shortcut_action(key: &Key, modifiers: ModifiersState) -> Option<ScrollAction> {
    if !modifiers.shift_key()
        || modifiers.control_key()
        || modifiers.alt_key()
        || modifiers.super_key()
    {
        return None;
    }
    match key {
        Key::Named(NamedKey::PageUp) => Some(ScrollAction::PageUp),
        Key::Named(NamedKey::PageDown) => Some(ScrollAction::PageDown),
        Key::Named(NamedKey::Home) => Some(ScrollAction::Top),
        Key::Named(NamedKey::End) => Some(ScrollAction::Bottom),
        _ => None,
    }
}

fn is_fullscreen_shortcut(key: &Key, modifiers: ModifiersState) -> bool {
    (modifiers == ModifiersState::SUPER | ModifiersState::SHIFT
        || (cfg!(target_os = "macos")
            && modifiers == ModifiersState::SUPER | ModifiersState::CONTROL))
        && matches!(key, Key::Character(value) if value.eq_ignore_ascii_case("f"))
}

fn xterm_modifier(modifiers: ModifiersState) -> u8 {
    1 + u8::from(modifiers.shift_key())
        + u8::from(modifiers.alt_key()) * 2
        + u8::from(modifiers.control_key()) * 4
}

fn control_byte(key: &Key) -> Option<u8> {
    let Key::Character(value) = key else {
        return None;
    };
    let character = value.chars().next()?;
    let byte = match character.to_ascii_lowercase() {
        'a'..='z' => (character.to_ascii_lowercase() as u8) - b'a' + 1,
        '[' => 0x1b,
        '\\' => 0x1c,
        ']' => 0x1d,
        '^' => 0x1e,
        '_' => 0x1f,
        '?' => 0x7f,
        _ => return None,
    };
    Some(byte)
}

fn key_char_str(key: &Key) -> Option<&str> {
    match key {
        Key::Character(value) if !value.is_empty() => Some(value.as_str()),
        _ => None,
    }
}

fn key_bytes(
    key: &Key,
    key_without_modifiers: &Key,
    text: Option<&str>,
    modifiers: ModifiersState,
    in_alt_screen: bool,
) -> Option<Vec<u8>> {
    if cfg!(target_os = "macos") && modifiers.super_key() {
        return None;
    }
    let mod_code = xterm_modifier(modifiers);
    match key {
        Key::Named(NamedKey::Enter) => {
            return Some(
                if modifiers.alt_key() && !modifiers.control_key() && !modifiers.super_key() {
                    b"\x1b\r".to_vec()
                } else {
                    b"\r".to_vec()
                },
            );
        }
        Key::Named(NamedKey::Backspace) => {
            if modifiers.control_key() && !modifiers.super_key() {
                return Some(if modifiers.alt_key() {
                    b"\x1b\x08".to_vec()
                } else {
                    b"\x08".to_vec()
                });
            }
            if modifiers.alt_key() && !modifiers.super_key() {
                return Some(b"\x1b\x7f".to_vec());
            }
            return Some(b"\x7f".to_vec());
        }
        Key::Named(NamedKey::Delete) => {
            if modifiers.alt_key()
                && !modifiers.control_key()
                && !modifiers.shift_key()
                && !modifiers.super_key()
            {
                return Some(if in_alt_screen {
                    b"\x1b[3;3~".to_vec()
                } else {
                    b"\x1bd".to_vec()
                });
            }
            if mod_code > 1 {
                return Some(format!("\x1b[3;{mod_code}~").into_bytes());
            }
            return Some(b"\x1b[3~".to_vec());
        }
        Key::Named(NamedKey::Tab) => {
            return Some(
                if modifiers.shift_key()
                    && !modifiers.control_key()
                    && !modifiers.alt_key()
                    && !modifiers.super_key()
                {
                    b"\x1b[Z".to_vec()
                } else {
                    b"\t".to_vec()
                },
            );
        }
        Key::Named(NamedKey::Escape) => return Some(b"\x1b".to_vec()),
        Key::Named(named) => {
            let csi_final = match named {
                NamedKey::ArrowUp => Some('A'),
                NamedKey::ArrowDown => Some('B'),
                NamedKey::ArrowRight => Some('C'),
                NamedKey::ArrowLeft => Some('D'),
                NamedKey::Home => Some('H'),
                NamedKey::End => Some('F'),
                _ => None,
            };
            if let Some(final_char) = csi_final {
                return Some(if mod_code == 1 {
                    vec![0x1b, b'[', final_char as u8]
                } else {
                    format!("\x1b[1;{mod_code}{final_char}").into_bytes()
                });
            }

            let tilde_code = match named {
                NamedKey::Insert => Some(2),
                NamedKey::PageUp => Some(5),
                NamedKey::PageDown => Some(6),
                _ => None,
            };
            if let Some(code) = tilde_code {
                return Some(if mod_code == 1 {
                    format!("\x1b[{code}~").into_bytes()
                } else {
                    format!("\x1b[{code};{mod_code}~").into_bytes()
                });
            }
        }
        _ => {}
    }

    if modifiers.control_key() && !modifiers.super_key() {
        let control = control_byte(key).or_else(|| control_byte(key_without_modifiers))?;
        return Some(if modifiers.alt_key() {
            vec![0x1b, control]
        } else {
            vec![control]
        });
    }

    if modifiers.alt_key() && !modifiers.control_key() && !modifiers.super_key() {
        if let Some(value) = text
            .filter(|v| !v.is_empty())
            .or_else(|| key_char_str(key))
            .or_else(|| key_char_str(key_without_modifiers))
        {
            let mut bytes = Vec::with_capacity(1 + value.len());
            bytes.push(0x1b);
            bytes.extend_from_slice(value.as_bytes());
            return Some(bytes);
        }
    }

    text.filter(|value| !value.is_empty())
        .map(|value| value.as_bytes().to_vec())
}

#[derive(Default)]
struct MouseButtons {
    left: bool,
    middle: bool,
    right: bool,
    last_code: u16,
}

impl MouseButtons {
    fn update(&mut self, button: MouseButton, state: ElementState) {
        let pressed = state == ElementState::Pressed;
        match button {
            MouseButton::Left => {
                self.left = pressed;
                self.last_code = 0;
            }
            MouseButton::Middle => {
                self.middle = pressed;
                self.last_code = 1;
            }
            MouseButton::Right => {
                self.right = pressed;
                self.last_code = 2;
            }
            _ => {}
        }
    }

    fn any(&self) -> bool {
        self.left || self.middle || self.right
    }

    fn motion_code(&self) -> u16 {
        if self.any() {
            self.last_code
        } else {
            3
        }
    }
}

fn mouse_button_code(button: MouseButton) -> Option<u16> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        MouseButton::Back => Some(8),
        MouseButton::Forward => Some(9),
        MouseButton::Other(index) => Some(2 + index),
    }
}

#[derive(Clone, Copy)]
struct MouseReport {
    button_code: u16,
    released: bool,
    motion: bool,
}

fn mouse_report(
    terminal: &Terminal,
    modes: terminal::MouseModes,
    report: MouseReport,
    position: PhysicalPosition<f64>,
    cell_size: (u32, u32),
    modifiers: ModifiersState,
) -> Option<Vec<u8>> {
    if !modes.enabled() {
        return None;
    }
    let (x, y) = terminal_cell(position, cell_size)?;
    if x >= terminal.cols() || y >= terminal.rows() {
        return None;
    }
    let x = x.saturating_add(1).min(u16::MAX as usize) as u16;
    let y = y.saturating_add(1).min(u16::MAX as usize) as u16;
    let modifier_bits = u16::from(modifiers.shift_key()) * 4
        + u16::from(modifiers.alt_key()) * 8
        + u16::from(modifiers.control_key()) * 16;
    let button = if report.released {
        3
    } else {
        report.button_code + u16::from(report.motion) * 32
    } + modifier_bits;

    if modes.sgr_encoding {
        let final_char = if report.released { 'm' } else { 'M' };
        Some(format!("\x1b[<{button};{x};{y}{final_char}").into_bytes())
    } else {
        Some(vec![
            0x1b,
            b'[',
            b'M',
            button.saturating_add(32).min(255) as u8,
            x.saturating_add(32).min(255) as u8,
            y.saturating_add(32).min(255) as u8,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_scrolling_extends_selection_beyond_the_viewport_in_both_directions() {
        let mut terminal = Terminal::new(8, 3);
        terminal.feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n6");
        let cell_size = (10, 20);
        let top = PhysicalPosition::new(10.0, 0.0);
        let bottom = PhysicalPosition::new(20.0, 80.0);
        for (from, to, delta) in [(bottom, top, 1), (top, bottom, -1)] {
            let mut selection = TextSelection::default();
            selection.begin(
                terminal.buffer_position(clamped_selection_cell(from, cell_size, &terminal)),
            );
            for _ in 0..3 {
                assert_eq!(selection_scroll_delta(to.y, cell_size, &terminal), delta);
                terminal.scroll_lines(delta);
                selection.extend(
                    terminal.buffer_position(clamped_selection_cell(to, cell_size, &terminal)),
                );
            }
            assert_eq!(selection_scroll_delta(to.y, cell_size, &terminal), 0);
            let range = selection.range().unwrap();
            assert_eq!(terminal.selected_text(range), "1\n2\n3\n4\n5\n6");
            let visible = terminal.visible_selection(range).unwrap();
            assert_eq!((visible.start.row, visible.end.row), (0, 2));
        }
        terminal.feed(b"\x1b[?1049h");
        assert_eq!(selection_scroll_delta(top.y, cell_size, &terminal), 0);
    }

    #[test]
    fn clipboard_shortcuts_recognize_platform_keys_and_preserve_terminal_control_keys() {
        let c = Key::Character("c".into());
        let v = Key::Character("v".into());
        let modifiers = if MACOS {
            ModifiersState::SUPER
        } else {
            ModifiersState::CONTROL | ModifiersState::SHIFT
        };
        assert_eq!(
            clipboard_shortcut(&Key::Character("\x03".into()), &c, modifiers),
            Some(ClipboardAction::Copy)
        );
        assert_eq!(
            clipboard_shortcut(&Key::Character("V".into()), &v, modifiers),
            Some(ClipboardAction::Paste)
        );
        for (key, byte) in [(&c, 3), (&v, 22)] {
            assert_eq!(clipboard_shortcut(key, key, ModifiersState::CONTROL), None);
            assert_eq!(
                key_bytes(key, key, None, ModifiersState::CONTROL, false),
                Some(vec![byte])
            );
        }
        assert_eq!(
            clipboard_shortcut(&c, &c, modifiers | ModifiersState::ALT),
            None
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_command_shortcuts_preserve_terminal_control_keys() {
        let c = Key::Character("c".into());
        let v = Key::Character("v".into());
        let comma = Key::Character(",".into());

        assert_eq!(clipboard_shortcut(&c, &c, ModifiersState::CONTROL), None);
        assert_eq!(clipboard_shortcut(&v, &v, ModifiersState::CONTROL), None);
        assert_eq!(
            key_bytes(&c, &c, None, ModifiersState::CONTROL, false),
            Some(vec![3])
        );
        assert_eq!(
            key_bytes(&c, &c, Some("c"), ModifiersState::SUPER, false),
            None
        );
        assert!(!is_command_palette_shortcut(
            &comma,
            &comma,
            ModifiersState::SUPER
        ));
    }

    #[test]
    fn bracketed_paste_wraps_clipboard_text_only_when_requested() {
        assert_eq!(paste_bytes("hello", false), b"hello");
        assert_eq!(paste_bytes("hello", true), b"\x1b[200~hello\x1b[201~");
    }

    #[test]
    fn selection_coordinates_clamp_to_visible_terminal_cells() {
        let terminal = Terminal::new(5, 3);
        let cell_size = (10, 20);
        let top_left =
            clamped_selection_cell(PhysicalPosition::new(-20.0, -20.0), cell_size, &terminal);
        let bottom_right =
            clamped_selection_cell(PhysicalPosition::new(1000.0, 1000.0), cell_size, &terminal);
        assert_eq!(top_left, CellPosition { col: 0, row: 0 });
        assert_eq!(bottom_right, CellPosition { col: 4, row: 2 });
        assert_eq!(
            terminal_selection_cell(PhysicalPosition::new(10.0, 10.0), cell_size, &terminal),
            Some(CellPosition { col: 0, row: 0 })
        );
    }

    #[test]
    fn maps_printable_and_control_keys() {
        assert_eq!(
            key_bytes(
                &Key::Character("a".into()),
                &Key::Character("a".into()),
                Some("a"),
                ModifiersState::empty(),
                false,
            ),
            Some(b"a".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Character("c".into()),
                &Key::Character("c".into()),
                Some("c"),
                ModifiersState::CONTROL,
                false,
            ),
            Some(vec![3])
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::ArrowLeft),
                &Key::Named(NamedKey::ArrowLeft),
                None,
                ModifiersState::empty(),
                false,
            ),
            Some(b"\x1b[D".to_vec())
        );
    }

    #[test]
    fn maps_ctrl_arrows_and_alt_word_deletion_keys() {
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::ArrowLeft),
                &Key::Named(NamedKey::ArrowLeft),
                None,
                ModifiersState::CONTROL,
                false,
            ),
            Some(b"\x1b[1;5D".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::ArrowRight),
                &Key::Named(NamedKey::ArrowRight),
                None,
                ModifiersState::CONTROL,
                false,
            ),
            Some(b"\x1b[1;5C".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::ArrowUp),
                &Key::Named(NamedKey::ArrowUp),
                None,
                ModifiersState::CONTROL,
                false,
            ),
            Some(b"\x1b[1;5A".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::ArrowDown),
                &Key::Named(NamedKey::ArrowDown),
                None,
                ModifiersState::CONTROL,
                false,
            ),
            Some(b"\x1b[1;5B".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::ArrowLeft),
                &Key::Named(NamedKey::ArrowLeft),
                None,
                ModifiersState::ALT,
                false,
            ),
            Some(b"\x1b[1;3D".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::ArrowRight),
                &Key::Named(NamedKey::ArrowRight),
                None,
                ModifiersState::ALT,
                false,
            ),
            Some(b"\x1b[1;3C".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::Backspace),
                &Key::Named(NamedKey::Backspace),
                None,
                ModifiersState::ALT,
                false,
            ),
            Some(b"\x1b\x7f".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::Backspace),
                &Key::Named(NamedKey::Backspace),
                None,
                ModifiersState::empty(),
                false,
            ),
            Some(b"\x7f".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::Delete),
                &Key::Named(NamedKey::Delete),
                None,
                ModifiersState::ALT,
                false,
            ),
            Some(b"\x1bd".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::Delete),
                &Key::Named(NamedKey::Delete),
                None,
                ModifiersState::ALT,
                true,
            ),
            Some(b"\x1b[3;3~".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::Delete),
                &Key::Named(NamedKey::Delete),
                None,
                ModifiersState::CONTROL,
                false,
            ),
            Some(b"\x1b[3;5~".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::Delete),
                &Key::Named(NamedKey::Delete),
                None,
                ModifiersState::empty(),
                false,
            ),
            Some(b"\x1b[3~".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Character("b".into()),
                &Key::Character("b".into()),
                None,
                ModifiersState::ALT,
                false,
            ),
            Some(b"\x1bb".to_vec())
        );
        assert_eq!(
            key_bytes(
                &Key::Named(NamedKey::Tab),
                &Key::Named(NamedKey::Tab),
                None,
                ModifiersState::SHIFT,
                false,
            ),
            Some(b"\x1b[Z".to_vec())
        );
    }

    #[test]
    fn fullscreen_shortcut_does_not_capture_control_shortcuts() {
        assert!(is_fullscreen_shortcut(
            &Key::Character("F".into()),
            ModifiersState::SUPER | ModifiersState::SHIFT
        ));
        assert!(!is_fullscreen_shortcut(
            &Key::Character("f".into()),
            ModifiersState::CONTROL | ModifiersState::SHIFT
        ));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn command_palette_shortcut_matches_platform_modifier_with_shift_p() {
        let app_shift = APP_SHORTCUT_MODIFIER | ModifiersState::SHIFT;
        assert!(is_command_palette_shortcut(
            &Key::Character("P".into()),
            &Key::Character("p".into()),
            app_shift
        ));
        assert!(is_command_palette_shortcut(
            &Key::Character("p".into()),
            &Key::Character("p".into()),
            app_shift
        ));
        assert!(is_command_palette_shortcut(
            &Key::Character("\x10".into()),
            &Key::Character("p".into()),
            app_shift
        ));
        assert!(!is_command_palette_shortcut(
            &Key::Character("p".into()),
            &Key::Character("p".into()),
            APP_SHORTCUT_MODIFIER
        ));
        assert!(!is_command_palette_shortcut(
            &Key::Character("P".into()),
            &Key::Character("p".into()),
            app_shift | ModifiersState::ALT
        ));
    }

    #[test]
    fn scroll_shortcuts_require_only_shift_modifier() {
        assert_eq!(
            scroll_shortcut_action(&Key::Named(NamedKey::PageUp), ModifiersState::SHIFT),
            Some(ScrollAction::PageUp)
        );
        assert_eq!(
            scroll_shortcut_action(&Key::Named(NamedKey::PageDown), ModifiersState::SHIFT),
            Some(ScrollAction::PageDown)
        );
        assert_eq!(
            scroll_shortcut_action(&Key::Named(NamedKey::Home), ModifiersState::SHIFT),
            Some(ScrollAction::Top)
        );
        assert_eq!(
            scroll_shortcut_action(&Key::Named(NamedKey::End), ModifiersState::SHIFT),
            Some(ScrollAction::Bottom)
        );
        assert_eq!(
            scroll_shortcut_action(&Key::Named(NamedKey::PageUp), ModifiersState::empty()),
            None
        );
        assert_eq!(
            scroll_shortcut_action(
                &Key::Named(NamedKey::PageUp),
                ModifiersState::SHIFT | ModifiersState::CONTROL
            ),
            None
        );
    }

    #[test]
    fn mouse_reporting_uses_terminal_cells_and_sgr_release_codes() {
        let modes = terminal::MouseModes {
            button_press: true,
            sgr_encoding: true,
            ..Default::default()
        };
        let terminal = Terminal::new(10, 4);
        let position = PhysicalPosition::new(12.0, 12.0);

        assert_eq!(
            mouse_report(
                &terminal,
                modes,
                MouseReport {
                    button_code: 0,
                    released: false,
                    motion: false,
                },
                position,
                (12, 24),
                ModifiersState::empty()
            ),
            Some(b"\x1b[<0;1;1M".to_vec())
        );
        assert_eq!(
            mouse_report(
                &terminal,
                modes,
                MouseReport {
                    button_code: 0,
                    released: true,
                    motion: false,
                },
                position,
                (12, 24),
                ModifiersState::empty()
            ),
            Some(b"\x1b[<3;1;1m".to_vec())
        );
        assert_eq!(
            mouse_report(
                &terminal,
                modes,
                MouseReport {
                    button_code: 0,
                    released: false,
                    motion: false,
                },
                PhysicalPosition::new(12.0, 11.0),
                (12, 24),
                ModifiersState::empty()
            ),
            None
        );
        assert_eq!(
            mouse_report(
                &terminal,
                modes,
                MouseReport {
                    button_code: 0,
                    released: false,
                    motion: false,
                },
                PhysicalPosition::new(11.0, 12.0),
                (12, 24),
                ModifiersState::empty()
            ),
            None
        );
    }
}
