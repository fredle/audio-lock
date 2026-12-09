//! The app UI: microphone locks, pinned default devices, activity log, plus a
//! tray icon so locking keeps running when the window is closed. The footer
//! with the auto-update toggle and version is required on every factory app.

use crate::audio::{Config, DeviceInfo, Engine};
use crate::i18n::{Lang, Strings, fill};
use crate::logic::{self, Flow, LockedMic, Pin, Slot};
use eframe::egui;
use std::sync::Arc;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const WIDTH: f32 = 520.0;
const HEIGHT: f32 = 580.0;
/// The app's Microsoft Store ID, for the "Rate it on the Store" line (src/rate.rs).
const STORE_ID: &str = "XPFFXW414XP0W3";

const ID_SHOW: &str = "show";
const ID_PAUSE: &str = "pause";
const ID_QUIT: &str = "quit";

pub fn run(args: Vec<String>) -> eframe::Result<()> {
    let start_hidden = args.iter().any(|a| a == "--minimized");
    let viewport = egui::ViewportBuilder::default()
        .with_title("Audio Lock")
        .with_inner_size([WIDTH, HEIGHT])
        .with_min_inner_size([420.0, 380.0])
        .with_visible(!start_hidden);
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Audio Lock",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(&cc.egui_ctx, start_hidden)))),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Microphones,
    Defaults,
    Activity,
}

struct Tray {
    _icon: TrayIcon,
    show_item: MenuItem,
    pause_item: CheckMenuItem,
    quit_item: MenuItem,
}

pub struct App {
    settings: crate::settings::Settings,
    version: String,
    /// "What would make this better?" (src/feedback.rs).
    feedback: crate::feedback::Feedback,
    /// The "Rate it on the Store" line (src/rate.rs).
    rate: crate::rate::RatePrompt,
    /// Engine counters already seen, to spot a lock holding or failing.
    seen_restored: u64,
    seen_failures: u64,
    engine: Arc<Engine>,
    tray: Option<Tray>,
    tab: Tab,
    autostart: bool,
    last_paused: bool,
    lang: Lang,
    t: &'static Strings,
}

impl App {
    fn new(ctx: &egui::Context, start_hidden: bool) -> Self {
        let settings = crate::settings::load();
        let lang = settings.language.unwrap_or_else(Lang::system);
        crate::theme::install_fonts(ctx, &[lang, Lang::system()]);
        let engine = Arc::new(Engine::start(
            Config {
                locks: settings.locked_mics.clone(),
                pins: settings.pins.clone(),
                paused: false,
                lang,
            },
            ctx.clone(),
        ));
        let tray = build_tray(ctx, engine.clone(), lang.strings());
        if tray.is_none() && start_hidden {
            // No tray to restore from: never leave the app invisible.
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }
        Self {
            settings,
            version: crate::update::current_version(),
            feedback: {
                let mut f = crate::feedback::Feedback::default();
                f.set_texts(lang.feedback_texts());
                f
            },
            rate: Default::default(),
            seen_restored: 0,
            seen_failures: 0,
            engine,
            tray,
            tab: Tab::Microphones,
            autostart: crate::autostart::is_enabled(),
            last_paused: false,
            lang,
            t: lang.strings(),
        }
    }

    fn set_language(&mut self, lang: Lang, ctx: &egui::Context) {
        self.lang = lang;
        self.t = lang.strings();
        self.feedback.set_texts(lang.feedback_texts());
        crate::theme::install_fonts(ctx, &[lang, Lang::system()]);
        self.engine.set_lang(lang);
        if let Some(tray) = &self.tray {
            tray.show_item.set_text(self.t.tray_open);
            tray.pause_item.set_text(self.t.pause_locking);
            tray.quit_item.set_text(self.t.tray_quit);
        }
        self.last_paused = !self.engine.paused();
        self.sync_tray();
        self.settings.language = Some(lang);
        crate::settings::save(&self.settings);
    }

    fn save_rules(&mut self) {
        crate::settings::save(&self.settings);
        self.engine
            .set_rules(self.settings.locked_mics.clone(), self.settings.pins.clone());
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let paused = self.engine.paused();
        let locks = self.settings.locked_mics.len();
        let pins = logic::Slot::ALL
            .iter()
            .filter(|s| self.settings.pins.get(**s).is_some())
            .count();
        let t = self.t;
        ui.horizontal_wrapped(|ui| {
            if paused {
                ui.colored_label(egui::Color32::from_rgb(220, 150, 40), t.paused);
                ui.weak(t.paused_hint);
            } else if locks + pins == 0 {
                ui.weak(t.nothing_locked);
            } else {
                ui.colored_label(egui::Color32::from_rgb(70, 170, 90), t.active);
                ui.weak(fill(
                    t.summary,
                    &[("locks", &locks.to_string()), ("pins", &pins.to_string())],
                ));
            }
        });
        let label = if paused {
            t.resume_locking
        } else {
            t.pause_locking
        };
        if ui.button(label).on_hover_text(t.pause_hint).clicked() {
            self.engine.set_paused(!paused);
        }
    }

    fn mics_tab(&mut self, ui: &mut egui::Ui) {
        let t = self.t;
        let (mics, ready, error): (Vec<DeviceInfo>, bool, Option<String>) = {
            let s = self.engine.state();
            (
                s.snapshot
                    .devices
                    .iter()
                    .filter(|d| d.flow == Flow::Record)
                    .cloned()
                    .collect(),
                s.snapshot.ready,
                s.snapshot.error.clone(),
            )
        };
        if let Some(e) = error {
            ui.colored_label(egui::Color32::from_rgb(220, 80, 80), e);
            return;
        }
        if !ready {
            ui.weak(t.looking_mics);
            return;
        }
        ui.label(t.mics_intro);
        ui.add_space(6.0);
        let mut changed = false;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if mics.is_empty() && self.settings.locked_mics.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.strong(t.no_mics);
                    ui.weak(t.no_mics_hint);
                });
            }
            for mic in &mics {
                let pos = self.settings.locked_mics.iter().position(|l| l.id == mic.id);
                ui.group(|ui| {
                    ui.set_width(ui.available_width());
                    let mut locked = pos.is_some();
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut locked, &mic.name).changed() {
                            if locked {
                                self.settings.locked_mics.push(LockedMic {
                                    id: mic.id.clone(),
                                    name: mic.name.clone(),
                                    level: mic.volume.unwrap_or(1.0),
                                });
                            } else if let Some(p) = pos {
                                self.settings.locked_mics.remove(p);
                            }
                            changed = true;
                        }
                    });
                    match pos.and_then(|p| self.settings.locked_mics.get_mut(p)) {
                        Some(lock) => {
                            let mut pct = logic::percent(lock.level) as f32;
                            ui.horizontal(|ui| {
                                ui.label(t.locked_at);
                                if ui
                                    .add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix("%").integer())
                                    .changed()
                                {
                                    lock.level = pct / 100.0;
                                    changed = true;
                                }
                            });
                            if let Some(v) = mic.volume {
                                ui.weak(fill(t.current_level, &[("n", &logic::percent(v).to_string())]));
                            }
                        }
                        None => {
                            if let Some(v) = mic.volume {
                                ui.weak(fill(t.level_not_locked, &[("n", &logic::percent(v).to_string())]));
                            }
                        }
                    }
                });
            }
            // Locked microphones that are currently unplugged.
            let mut remove: Option<usize> = None;
            for (i, lock) in self.settings.locked_mics.iter().enumerate() {
                if mics.iter().any(|m| m.id == lock.id) {
                    continue;
                }
                ui.group(|ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(fill(t.not_connected, &[("name", &lock.name)]));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(t.remove).clicked() {
                                remove = Some(i);
                            }
                        });
                    });
                    ui.weak(fill(
                        t.will_lock,
                        &[("n", &logic::percent(lock.level).to_string())],
                    ));
                });
            }
            if let Some(i) = remove {
                self.settings.locked_mics.remove(i);
                changed = true;
            }
        });
        if changed {
            self.save_rules();
        }
    }

    fn defaults_tab(&mut self, ui: &mut egui::Ui) {
        let t = self.t;
        let (devices, defaults, ready) = {
            let s = self.engine.state();
            (
                s.snapshot.devices.clone(),
                s.snapshot.defaults.clone(),
                s.snapshot.ready,
            )
        };
        if !ready {
            ui.weak(t.looking_devices);
            return;
        }
        ui.label(t.pin_intro);
        ui.add_space(6.0);
        let mut changed = false;
        for slot in Slot::ALL {
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.strong(t.slot_label(slot));
                let pinned = self.settings.pins.get(slot).cloned();
                let selected = match &pinned {
                    None => t.not_pinned.to_string(),
                    Some(p) if devices.iter().any(|d| d.id == p.id) => p.name.clone(),
                    Some(p) => fill(t.not_connected, &[("name", &p.name)]),
                };
                let options: Vec<&DeviceInfo> =
                    devices.iter().filter(|d| d.flow == slot.flow()).collect();
                egui::ComboBox::from_id_salt(slot.index())
                    .width(ui.available_width() - 8.0)
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(pinned.is_none(), t.not_pinned).clicked() {
                            self.settings.pins.set(slot, None);
                            changed = true;
                        }
                        for d in &options {
                            let is = pinned.as_ref().is_some_and(|p| p.id == d.id);
                            if ui.selectable_label(is, &d.name).clicked() {
                                self.settings.pins.set(
                                    slot,
                                    Some(Pin {
                                        id: d.id.clone(),
                                        name: d.name.clone(),
                                    }),
                                );
                                changed = true;
                            }
                        }
                    });
                if options.is_empty() {
                    ui.weak(t.no_devices);
                } else if let Some(cur) = defaults[slot.index()]
                    .as_ref()
                    .and_then(|id| devices.iter().find(|d| &d.id == id))
                {
                    ui.weak(fill(t.windows_using, &[("name", &cur.name)]));
                }
            });
        }
        if changed {
            self.save_rules();
        }
    }

    fn activity_tab(&mut self, ui: &mut egui::Ui) {
        let t = self.t;
        let entries = self.engine.state().log.newest_first();
        ui.horizontal(|ui| {
            ui.label(t.activity_intro);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!entries.is_empty(), egui::Button::new(t.clear))
                    .clicked()
                {
                    self.engine.state().log.clear();
                }
            });
        });
        ui.add_space(6.0);
        if entries.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.strong(t.nothing_yet);
                ui.weak(t.nothing_yet_hint);
            });
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for e in &entries {
                ui.horizontal_wrapped(|ui| {
                    ui.weak(&e.time);
                    if e.count > 1 {
                        ui.label(format!("{} (x{})", e.message, e.count));
                    } else {
                        ui.label(&e.message);
                    }
                });
            }
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let t = self.t;
        ui.horizontal(|ui| {
            let mut auto_update = self.settings.auto_update;
            if ui
                .checkbox(&mut auto_update, t.auto_update)
                .on_hover_text(t.auto_update_hint)
                .changed()
            {
                self.settings.auto_update = auto_update;
                crate::settings::save(&self.settings);
            }
            if ui
                .checkbox(&mut self.autostart, t.start_with_windows)
                .on_hover_text(t.start_hint)
                .changed()
            {
                crate::autostart::set_enabled(self.autostart);
            }
        });
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.weak(format!("v{}", self.version));
                ui.add_space(8.0);
                self.feedback.link(ui);
                let mut chosen = self.lang;
                egui::ComboBox::from_id_salt("language")
                    .selected_text(egui::RichText::new(self.lang.name()).small())
                    .show_ui(ui, |ui| {
                        for lang in Lang::ALL {
                            ui.selectable_value(&mut chosen, lang, lang.name());
                        }
                    })
                    .response
                    .on_hover_text(t.language);
                if chosen != self.lang {
                    self.set_language(chosen, ui.ctx());
                }
            });
        });
        if self.rate.show(ui, &mut self.settings.rate, STORE_ID, Some(self.lang.code()), false) {
            crate::settings::save(&self.settings);
        }
    }

    /// Feeds the Store line: a lock that held (a level or default put back)
    /// is a good moment; a lost device, refused change or stopped engine
    /// hides it.
    fn track_rate_moments(&mut self) {
        let (restored, failures, stopped) = {
            let s = self.engine.state();
            (s.restored, s.failures, s.snapshot.error.is_some())
        };
        if restored != self.seen_restored {
            self.seen_restored = restored;
            if self.rate.good_moment(&mut self.settings.rate, &self.version, STORE_ID) {
                crate::settings::save(&self.settings);
            }
        }
        if failures != self.seen_failures || stopped {
            self.seen_failures = failures;
            self.rate.bad_moment();
        }
    }

    fn sync_tray(&mut self) {
        let paused = self.engine.paused();
        if paused == self.last_paused {
            return;
        }
        self.last_paused = paused;
        if let Some(t) = &self.tray {
            t.pause_item.set_checked(paused);
            let _ = t._icon.set_tooltip(Some(if paused {
                self.t.tray_paused
            } else {
                "Audio Lock"
            }));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui_root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui_root.ctx().clone();

        // Closing the window keeps locking alive in the tray.
        if self.tray.is_some() && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::P)) {
            let p = self.engine.paused();
            self.engine.set_paused(!p);
        }
        for (key, tab) in [
            (egui::Key::Num1, Tab::Microphones),
            (egui::Key::Num2, Tab::Defaults),
            (egui::Key::Num3, Tab::Activity),
        ] {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key)) {
                self.tab = tab;
            }
        }
        self.sync_tray();
        self.track_rate_moments();

        egui::Panel::bottom("footer").show(ui_root, |ui| self.footer(ui));
        let t = self.t;
        egui::CentralPanel::default().show(ui_root, |ui| {
            self.header(ui);
            ui.separator();
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Microphones, t.tab_mics);
                ui.selectable_value(&mut self.tab, Tab::Defaults, t.tab_defaults);
                let n = self.engine.state().log.len();
                let label = if n == 0 {
                    t.tab_activity.to_string()
                } else {
                    fill(t.tab_activity_n, &[("n", &n.to_string())])
                };
                ui.selectable_value(&mut self.tab, Tab::Activity, label);
            });
            ui.separator();
            match self.tab {
                Tab::Microphones => self.mics_tab(ui),
                Tab::Defaults => self.defaults_tab(ui),
                Tab::Activity => self.activity_tab(ui),
            }
        });
            let feedback_ctx = ui_root.ctx().clone();
        self.feedback.show(&feedback_ctx, &self.version, false);
    }
}

/// 32x32 blue disc with a white padlock-like glyph.
fn make_icon() -> Option<Icon> {
    // The same drawn mark as the exe icon (assets/make-icon.ps1), 64 x 64 RGBA.
    Icon::from_rgba(include_bytes!("../assets/icon-64.rgba").to_vec(), 64, 64).ok()
}

fn build_tray(ctx: &egui::Context, engine: Arc<Engine>, t: &Strings) -> Option<Tray> {
    let menu = Menu::new();
    let show = MenuItem::with_id(ID_SHOW, t.tray_open, true, None);
    let pause = CheckMenuItem::with_id(ID_PAUSE, t.pause_locking, true, false, None);
    let quit = MenuItem::with_id(ID_QUIT, t.tray_quit, true, None);
    menu.append_items(&[&show, &pause, &PredefinedMenuItem::separator(), &quit])
        .ok()?;
    let icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("Audio Lock")
        .with_icon(make_icon()?)
        .build()
        .ok()?;

    let show_ctx = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = e
        {
            show_window(&show_ctx);
        }
    }));
    let menu_ctx = ctx.clone();
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| match e.id.as_ref() {
        ID_SHOW => show_window(&menu_ctx),
        // The check item flips itself; mirror it into the engine.
        ID_PAUSE => {
            let p = engine.paused();
            engine.set_paused(!p);
            menu_ctx.request_repaint();
        }
        ID_QUIT => std::process::exit(0),
        _ => {}
    }));
    Some(Tray {
        _icon: icon,
        show_item: show,
        pause_item: pause,
        quit_item: quit,
    })
}

fn show_window(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}
