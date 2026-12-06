//! The overlay on screen: pieces placed like layer-shell surfaces, on
//! Wayland or X11 (see `display.rs`).
//!
//! * the dim: one translucent black buffer over the whole output;
//! * the panel: the side menu, slid in from its edge by animating its margin
//!   (its buffer is drawn once, not on every frame); it takes the keyboard
//!   while the overlay is open, and the overlay goes away as soon as another
//!   window takes it (Alt+Tab, a click elsewhere), like Steam's;
//! * the clock, in a corner on the other side, redrawn once a second (or
//!   the small one, in the panel's status line, with the network and the
//!   battery, read again once a second);
//! * the manual, when opened: a page over the whole screen (see
//!   `manual_view.rs`);
//! * the help prompts, at the bottom like EmulationStation's, inside the dim.
//!
//! Where the display can (Wayland's `wp_alpha_modifier`, KWin 6.1+ and labwc
//! 0.9+; X11's window opacity, with a compositing manager) they fade in as
//! well, by the compositor: nothing is drawn again for the fade. (A
//! single-pixel buffer stretched by `wp_viewporter` would make the dim free,
//! but software compositors filter it to nothing; a full buffer works
//! everywhere.)
//!
//! The dim comes first: its size is the output's, which the rest is sized
//! from.

use std::os::fd::AsFd;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow};
use chrono::{Local, Timelike};
use smithay_client_toolkit::compositor::CompositorHandler;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::channel::{self, Channel};
use smithay_client_toolkit::reexports::calloop::generic::Generic;
use smithay_client_toolkit::reexports::calloop::signals::{Signal, Signals};
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay_client_toolkit::reexports::calloop::{
    EventLoop, Interest, LoopHandle, Mode, PostAction, RegistrationToken,
};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{
    KeyEvent, KeyboardHandler, Keymap, Keysym, Modifiers, RawModifiers,
};
use smithay_client_toolkit::seat::pointer::{
    CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec,
};
use smithay_client_toolkit::seat::touch::TouchHandler;
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::{delegate_registry, registry_handlers};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface, wl_touch};
use wayland_client::{Connection, QueueHandle};
use wayland_protocols::wp::alpha_modifier::v1::client::wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1;
use wayland_protocols::wp::alpha_modifier::v1::client::wp_alpha_modifier_v1::WpAlphaModifierV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use x11rb::connection::Connection as _;
use x11rb::protocol::Event as XEvent;
use x11rb::protocol::xproto::{self, NotifyDetail, NotifyMode};

use crate::achievements::{Account, GameId};
use crate::config::{self, Config, OskView, Side, TakeKeyboard, VerticalPosition};
use crate::controls::Mapping;
use crate::emulator::{EmuAction, Emulator, Request, Typist};
use crate::i18n::Translator;
use crate::input::{self, Input, Nav, Pad};
use crate::manual::Manual;
use crate::playtime::PlayClock;
use crate::savestates::StateMode;
use crate::sound::{Sound, Sounds};
use crate::system::audio::devices::{Action, Snapshot};
use crate::system::audio::hub::Hub;
use crate::system::brightness::{self, Screens};
use crate::system::performance::Performance;
use crate::system::power::PowerAction;
use crate::system::status::Status;
use crate::system::{Control, Found, Msg, STEP, Setter, SliderKind, VolumeChange};
use crate::theme::MenuTheme;
use crate::toast::Toast;
use crate::trace::{self, trace};
use crate::ui::audio::AudioMenu;
use crate::ui::clock::Clock;
use crate::ui::help::{Help, Prompt};
use crate::ui::icons::Icon;
use crate::ui::layout::Layout;
use crate::ui::osk::{Action as OskAction, Direction, Labels, Osk};
use crate::ui::panel::{
    InfoSheet, MIN_SCROLL, MenuAction, MenuItem, Panel, Shows, StatusBar, Target,
};
use crate::ui::power::{self, PowerRow};
use crate::ui::states::StatesMenu;
use crate::ui::text::Fonts;
use crate::volume;
use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify};
use retrobox_input::press::TAP_MAX;
use retrobox_input::{es_settings, launch, paths};

mod achievements_view;
mod display;
mod manual_view;
mod task_view;
mod toast_view;

use display::{Display, FRAME_WAIT, Piece, Spec, Sub, SurfaceId, X11};
use manual_view::ManualState;
use task_view::TaskView;

const FRAME: Duration = Duration::from_millis(16);
/// How long a controller direction is held before it repeats, and how often
/// it does then.
const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_INTERVAL: Duration = Duration::from_millis(70);
/// How long Quit is held down to quit without saving, where a tap saves
/// first, and how often its ring fills meanwhile (from `TAP_MAX` on: a
/// press let go before the ring is full does nothing).
const QUIT_HOLD: Duration = Duration::from_secs(1);
const HOLD_FRAME: Duration = Duration::from_millis(33);
/// How much of the screen's width the right stick adds to (or takes from)
/// the on-screen keyboard's per step.
const OSK_STEP: f32 = 0.02;
/// Space between the clock and the screen edge when it is at the top or bottom.
const CLOCK_MARGIN: f32 = crate::ui::clock::MARGIN;
/// How long the panel waits, at most, for the volume before it shows.
const CONTROLS_WAIT: Duration = Duration::from_millis(60);
/// How long the brightness slider waits to know the primary screen
/// (`kscreen-doctor` takes a while).
const PRIMARY_WAIT: Duration = Duration::from_millis(1500);

/// How often the status line (time, network, battery) is read again.
const STATUS_EVERY: Duration = Duration::from_secs(1);

/// A slider's label.
fn slider_label(translator: &Translator, kind: SliderKind) -> String {
    translator.text(match kind {
        SliderKind::Brightness => "menu-brightness",
        SliderKind::Volume => "menu-volume",
    })
}

/// How the overlay was left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Back to what was on screen: "Continue", back, the shortcut that opened
    /// the overlay again, a click outside, another window taking the focus.
    Back,
    /// An emulator action, done once the overlay is gone.
    Request(Request),
    /// Quit, leaving the automatic state as it is (the game does not load it).
    Quit,
    /// Save in the automatic slot, then quit.
    SaveAndQuit,
    /// Quit without saving where the game loads the automatic state: it is
    /// forgotten.
    QuitUnsaved,
    /// Sleep, restart or turn off, once the overlay is gone.
    Power(PowerAction),
    /// The power options' popup, once the overlay is gone (see `--power`).
    PowerOptions,
    /// The on-screen keyboard's overlay key: the overlay opens once the
    /// keyboard is gone.
    Overlay,
    /// The task screen is done: the process exits with this status.
    Task(u8),
}

impl Outcome {
    /// Whether the game ends with it.
    const fn ends_game(self) -> bool {
        matches!(self, Self::Quit | Self::SaveAndQuit | Self::QuitUnsaved)
    }
}

/// Everything the overlay shows, prepared before it connects to the display.
/// Where the power options (sleep, restart, turn off) are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerOptions {
    /// Nowhere (nothing can do them).
    None,
    /// The System page's first row opens their popup.
    Row,
    /// The overlay is their popup (`--power`): the entries are the options,
    /// in the middle of the screen.
    Popup,
}

pub struct Content {
    pub config: Config,
    pub theme: MenuTheme,
    pub fonts: Fonts,
    pub title: String,
    pub subtitle: String,
    /// What the header shows when there is no title (the system's menu).
    pub emblem: Option<Icon>,
    pub items: Vec<MenuItem>,
    /// The round buttons under the entries (continue, quit, System).
    pub buttons: Vec<MenuItem>,
    /// What the System page offers besides the power options (the update).
    pub power: Vec<PowerAction>,
    /// Where the power options (sleep, restart, turn off) are.
    pub power_options: PowerOptions,
    /// The Nintendo Switch's performance profiles, on its power page.
    pub performance: Option<Performance>,
    pub clock_formats: (String, String),
    pub locale: chrono::Locale,
    pub pads: Vec<Pad>,
    /// The controllers, once they are found: they take longer than the
    /// overlay to show.
    pub new_pads: Option<Channel<Vec<Pad>>>,
    pub emulator: Emulator,
    /// The save and load pages, when the emulator's states can be managed.
    pub states: Option<StatesMenu>,
    /// The game's manual, when it has one that can be shown.
    pub manual: Option<Manual>,
    /// The game's page, when something is known about it.
    pub info: Option<InfoSheet>,
    /// What the game's pad-to-keyboard profile does (the controls page).
    pub mappings: Vec<Mapping>,
    /// The time played, while a game runs.
    pub play: Option<PlayClock>,
    /// The `RetroAchievements` account and the game, when it has achievements.
    pub cheevos: Option<(Account, GameId)>,
    /// For the texts that change while the menu is open (the disc line).
    pub translator: Translator,
    /// When the process started, to log how long the menu took to show.
    pub launched: Instant,
    /// The small clock's format, when the clock is the small one (in the
    /// status line) rather than the big one.
    pub small_clock: Option<String>,
    /// Whether the battery's percentage shows in the status line.
    pub battery_percent: bool,
    /// Whether the menu takes the keyboard (and the focus) from the game.
    pub take_keyboard: bool,
    /// Show the on-screen keyboard instead of the menu.
    pub osk: bool,
    /// Show the task screen (an installer or a download) instead of the menu.
    pub task: Option<crate::task::Options>,
    /// A toast instead of the menu (`--toast`).
    pub toast: Option<Toast>,
    /// Where the volume keys' presses after the first one come from, for
    /// their toast (see `volume`).
    pub toast_feed: Option<std::os::unix::net::UnixDatagram>,
    /// What the threads that read find (the volume, the display settings'
    /// primary screen), and how more threads send it.
    pub controls: Option<Channel<Msg>>,
    /// The screens, for the brightness slider.
    pub screens: Screens,
}

/// Redraws of the panel, the keyboard and the task screen put off while
/// the compositor has not shown their last frame yet: a finger dragging
/// the list (or selecting the output) moves more often than the screen
/// refreshes, and every buffer drawn costs the game under the overlay an
/// upload; the next frame callback draws what changed meanwhile, once (a
/// timer, when none comes).
#[derive(Debug, Default)]
struct Late {
    panel: bool,
    osk: bool,
    task: bool,
    /// The timer that draws them anyway, while it is set.
    timer: Option<RegistrationToken>,
}

/// The panel's frames.
#[derive(Debug, Default)]
struct Frames {
    /// The last one, drawn over for the next one.
    last: Option<tiny_skia::Pixmap>,
    stats: FrameStats,
}

/// What the panel's frames cost over a second or so (logged with
/// `RUST_LOG=debug`): what tells an overlay that draws too slowly from a
/// compositor that shows its frames too slowly, on a given machine.
#[derive(Debug, Default)]
struct FrameStats {
    since: Option<Instant>,
    frames: u32,
    drawing: Duration,
    handing: Duration,
    /// Frames drawn by the timer: the compositor's frame callback did not
    /// come in time (Wayland), or the pace was kept (X11).
    forced: u32,
}

impl FrameStats {
    fn add(&mut self, drawing: Duration, handing: Duration) {
        let since = *self.since.get_or_insert_with(Instant::now);
        self.frames += 1;
        self.drawing += drawing;
        self.handing += handing;
        let elapsed = since.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let each = |total: Duration| total.as_secs_f32() * 1000.0 / self.frames as f32;
            log::debug!(
                "menu: {} frames in {:.1} s, {:.2} ms drawing and {:.2} ms handing over \
                 each, {} drawn by the timer (no frame callback, or X11's pace)",
                self.frames,
                elapsed.as_secs_f32(),
                each(self.drawing),
                each(self.handing),
                self.forced
            );
            *self = Self::default();
        }
    }
}

struct State {
    display: Display,
    /// Whether the menu has the keyboard focus.
    focused: bool,
    handle: LoopHandle<'static, State>,

    content: Content,
    dim: Piece,
    panel: Option<(Panel, Piece)>,
    /// The on-screen keyboard, instead of the panel and the clock.
    osk: Option<(Osk, Piece)>,
    /// Where a press went down on the on-screen keyboard.
    osk_press: Option<OskPress>,
    /// The compositor's keymap, as a layout (Wayland).
    keymap: Option<Layout>,
    /// Types for the on-screen keyboard, off the event loop.
    typist: Option<Typist>,
    /// When the on-screen keyboard started to slide out.
    closing: Option<Instant>,
    clock: Option<(Clock, Piece)>,
    /// The help style, at this screen's size.
    help: Option<Help>,
    /// The menu's help prompts, on the dim.
    menu_help: Option<Sub>,
    manual: ManualState,
    /// The task screen, instead of everything else.
    task: Option<TaskView>,
    /// The toast mode's card.
    toast: Option<toast_view::Shown>,
    /// The controller direction held, repeating like a held key.
    repeat: Option<(Nav, RegistrationToken)>,
    /// Quit held down (Confirm, or the pointer on it): since when, and the
    /// timer that fills its ring.
    quit_hold: Option<(Instant, RegistrationToken)>,
    started: Option<Instant>,
    outcome: Option<Outcome>,
    /// What applies each slider's changes.
    setters: Vec<Setter>,
    /// Whether ES's option to set the volume with the right stick is on.
    stick_volume: bool,
    /// What the menu's help prompts were drawn for (a page open, what kind
    /// of thing selected).
    menu_help_shown: Option<(bool, Focus, bool, bool)>,
    /// Redraws put off until the compositor shows the last frame.
    late: Late,
    frames: Frames,
    /// What follows the sound server, once it is known to be there.
    audio: Option<Box<Hub>>,
    /// The outputs and profiles, as last sent while the audio page is open.
    devices: Option<Snapshot>,
    /// What each row of the audio page asks for (nothing for a header).
    audio_rows: Vec<Option<Action>>,
    /// What each row of the power page does (nothing for a header).
    power_rows: Vec<Option<PowerRow>>,
    /// Which list page is open, if one is.
    list: Option<ListKind>,
    /// The menu's sounds.
    sounds: Sounds,
    /// The achievements, once asked for.
    cheevos: achievements_view::Cheevos,
    /// The button whose function is to show, and the timer that shows it.
    tooltip: Option<(usize, RegistrationToken)>,
    /// The button (or finger) held on the panel, and what it turned into.
    press: Option<Press>,
    /// The finger touching the screen (one at a time).
    finger: Option<(i32, SurfaceId, (f64, f64))>,
    /// Whether the brightness slider's screen is settled.
    brightness_settled: bool,
    /// The threads' findings, until the panel is there (then a source of
    /// the event loop).
    controls: Option<Channel<Msg>>,
}

/// Where a press went down, with the on-screen keyboard shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OskPress {
    /// Outside the keyboard: closes it on release.
    Outside,
    /// On the keyboard's frame, between keys.
    Frame,
    Key(usize),
}

/// The button held on the panel (or a finger on it).
#[derive(Debug, Clone, Copy)]
struct Press {
    start: (f64, f64),
    /// What it went down on.
    target: Option<Target>,
    gesture: Gesture,
}

/// What a press turned into, once it moved.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Gesture {
    /// Not moved (yet): a tap on release.
    Tap,
    /// Dragged up or down: the entries scroll with it.
    Scroll,
    /// Dragged along a slider: it follows.
    Slide(usize),
}

/// How far a press moves before it is a drag, in rows.
const DRAG_THRESHOLD: f32 = 0.3;

/// What kind of thing is selected, for the help prompts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Item,
    Button,
    /// Quit, which saves first unless it is held.
    Quit,
    Slider,
    /// The volume's slider: A mutes it.
    Volume,
    /// A page that only shows something.
    Page(Shows),
}

impl Focus {
    fn of(panel: &Panel) -> Self {
        if let Some(shows) = panel.page_shows() {
            return Self::Page(shows);
        }
        match panel.selected() {
            Target::Item(_) => Self::Item,
            Target::Button(_)
                if panel.selected_action() == Some(MenuAction::Quit { autosave: true }) =>
            {
                Self::Quit
            }
            Target::Button(_) => Self::Button,
            Target::Slider(_)
                if panel.selected_action() == Some(MenuAction::Slider(SliderKind::Volume)) =>
            {
                Self::Volume
            }
            Target::Slider(_) => Self::Slider,
        }
    }
}

/// How long a round button stays highlighted before its function shows.
const TOOLTIP_DELAY: Duration = Duration::from_millis(1200);

/// The list pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListKind {
    /// The audio outputs and profiles.
    Audio,
    /// Sleep; outside games, restart and turn off.
    Power,
}

/// The task screen, when that is what to show: nothing else may get the
/// keys while an installer asks for a password.
fn start_task(content: &mut Content, display: &mut Display) -> Option<TaskView> {
    let task = content.task.take().map(TaskView::new)?;
    content.take_keyboard = true;
    display.take_whole_keyboard();
    Some(task)
}

/// What closes the overlay from outside: SIGUSR1 (the overlay started
/// again: the hotkey, a keyboard shortcut), being stopped, and (the menu,
/// when `launch`) a game starting or ending.
fn watch_closers(handle: &LoopHandle<'static, State>, launch: bool) -> Result<()> {
    let signals = Signals::new(&[Signal::SIGUSR1, Signal::SIGTERM, Signal::SIGINT])?;
    handle
        .insert_source(signals, |_, &mut (), state| {
            state.outcome = Some(Outcome::Back);
        })
        .map_err(|err| anyhow!("cannot watch signals: {}", err.error))?;
    if launch && let Err(err) = watch_launch(handle) {
        log::warn!("{err:#}");
    }
    Ok(())
}

/// Close when a game starts or ends meanwhile (the launcher writes
/// `launch.json`): there is no menu to show then.
fn watch_launch(handle: &LoopHandle<'static, State>) -> Result<()> {
    let dir = paths::runtime_dir();
    let inotify = Inotify::init(InitFlags::IN_NONBLOCK | InitFlags::IN_CLOEXEC)
        .context("cannot follow the game's launch")?;
    inotify
        .add_watch(
            &dir,
            AddWatchFlags::IN_CLOSE_WRITE | AddWatchFlags::IN_MOVED_TO,
        )
        .with_context(|| format!("cannot watch {}", dir.display()))?;
    handle
        .insert_source(
            Generic::new(inotify, Interest::READ, Mode::Level),
            |_, inotify, state| {
                let events = inotify.read_events().unwrap_or_default();
                let launch_changed = events.iter().any(|event| {
                    event
                        .name
                        .as_deref()
                        .is_some_and(|name| name == launch::LAUNCH_FILE)
                });
                if launch_changed && launch::busy() {
                    log::info!("a game is starting or ending: closing");
                    state.outcome.get_or_insert(Outcome::Back);
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|err| anyhow!("cannot follow the game's launch: {}", err.error))?;
    Ok(())
}

/// A pointer event, whichever the display.
pub(crate) struct PointerInput {
    surface: SurfaceId,
    /// On the surface, in pixels.
    position: (f64, f64),
    kind: PointerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PointerKind {
    Enter,
    Leave,
    Motion,
    Press(u32),
    Release(u32),
    /// Wheel notches, down when positive.
    Wheel(i32),
}

/// Show the overlay until the user leaves it: on Wayland with layer-shell,
/// else on X11 (an X11 session, or `XWayland` where the compositor has no
/// layer-shell).
pub fn run(mut content: Content) -> Result<(Outcome, Emulator, Vec<Setter>)> {
    let mut event_loop: EventLoop<'static, State> =
        EventLoop::try_new().context("cannot create the event loop")?;
    let handle = event_loop.handle();
    let mut display = match connect_wayland(&handle, content.config.compositor_scaling) {
        Ok(display) => display,
        Err(wayland) => {
            log::info!("{wayland:#}: trying X11");
            connect_x11(&handle)
                .with_context(|| format!("{wayland:#}"))
                .context("no display to show the overlay on")?
        }
    };

    // On X11 the game cannot keep the focus: a window manager keeps a
    // focused fullscreen window above everything, and xfwm4 even shows it
    // outside its compositor (it asks to bypass it), where nothing can be
    // drawn over it. Taking the focus is what puts the overlay on top.
    // (the on-screen keyboard cannot: what it types would go to itself)
    if content.config.take_keyboard == TakeKeyboard::Auto && display.x11().is_some() && !content.osk
    {
        content.take_keyboard = true;
    }
    let toast = toast_view::card(&mut content, &display)?;

    watch_closers(&handle, content.task.is_none())?;

    wait_for_pads(&handle, content.new_pads.take())?;

    let task = start_task(&mut content, &mut display);

    // the dim comes first: its size is the screen's, which the rest is sized from
    // (the task screen is drawn on it: on Wayland it is what gets the keys)
    // (the toast is drawn on it too, sized to the card)
    let dim = display.create_piece(dim_spec(
        toast.as_ref(),
        content.config.side,
        task.is_some(),
    ));
    if let Some(window) = dim.x11_window()
        && content.take_keyboard
    {
        grab_keyboard(&handle, window)?;
    }
    let mut state = State {
        sounds: toast_view::sounds(toast.as_ref(), content.config.sound_volume),
        display,
        focused: false,
        handle,
        content,
        dim,
        panel: None,
        osk: None,
        osk_press: None,
        keymap: None,
        typist: None,
        closing: None,
        clock: None,
        help: None,
        menu_help: None,
        manual: ManualState::default(),
        task,
        toast,
        repeat: None,
        quit_hold: None,
        started: None,
        outcome: None,
        setters: Vec::new(),
        press: None,
        finger: None,
        stick_volume: es_settings::right_stick_volume(),
        menu_help_shown: None,
        late: Late::default(),
        frames: Frames::default(),
        audio: None,
        devices: None,
        audio_rows: Vec::new(),
        power_rows: Vec::new(),
        list: None,
        cheevos: achievements_view::Cheevos::default(),
        tooltip: None,
        brightness_settled: false,
        controls: None,
    };
    state.controls = state.content.controls.take();

    while state.outcome.is_none() {
        // x11rb queues the events it reads while waiting for a reply (any
        // drawing may): the socket does not become readable for those again
        state.x11_events();
        state.x11_configures();
        state.display.flush();
        event_loop
            .dispatch(None, &mut state)
            .context("event loop error")?;
    }
    let outcome = match (state.outcome, &state.task) {
        // stopped (a signal, the compositor closing it): the screen's own answer
        (Some(Outcome::Back) | None, Some(task)) => Outcome::Task(task.quit_status()),
        (outcome, _) => outcome.unwrap_or(Outcome::Back),
    };
    state.slide_out(&mut event_loop);
    // what is still to be typed goes out before the keyboard is gone
    drop(state.typist.take());
    // Hide the overlay first, then hand the controllers back once the button
    // that closed it is up (see input.rs); a game that ends gets them at
    // once, Quit still held (its release reaching the game does no harm).
    let mut pads = std::mem::take(&mut state.content.pads);
    let emulator = std::mem::replace(&mut state.content.emulator, Emulator::none());
    let State {
        display, setters, ..
    } = state;
    if let Display::X11(x11) = &display {
        x11.restore_focus();
    }
    display.flush();
    drop(display);
    if !outcome.ends_game() {
        input::wait_released(&mut pads);
    }
    drop(pads);
    Ok((outcome, emulator, setters))
}

/// The Wayland compositor, if it has what the overlay needs.
fn connect_wayland(
    handle: &LoopHandle<'static, State>,
    compositor_scaling: bool,
) -> Result<Display> {
    let conn = Connection::connect_to_env().context("no Wayland compositor")?;
    let (globals, queue) = registry_queue_init(&conn).context("cannot list the Wayland globals")?;
    let wl = display::bind_wayland(conn.clone(), &globals, queue.handle(), compositor_scaling)?;
    WaylandSource::new(conn, queue)
        .insert(handle.clone())
        .map_err(|err| anyhow!("cannot watch the Wayland socket: {}", err.error))?;
    Ok(Display::Wayland(Box::new(wl)))
}

/// The X server, its events read in the event loop.
fn connect_x11(handle: &LoopHandle<'static, State>) -> Result<Display> {
    let x11 = X11::connect()?;
    let fd = x11.conn.stream().as_fd().try_clone_to_owned()?;
    handle
        .insert_source(
            Generic::new(fd, Interest::READ, Mode::Level),
            |_, _, state| {
                state.x11_events();
                Ok(PostAction::Continue)
            },
        )
        .map_err(|err| anyhow!("cannot watch the X11 connection: {}", err.error))?;
    Ok(Display::X11(x11))
}

/// Read a controller's events, and grab it once `GRAB_WAIT` has passed
/// (one whose buttons are not all up yet is grabbed by then anyway).
fn watch_pad(handle: &LoopHandle<'static, State>, pad: &Pad) -> Result<()> {
    let fd = pad.device.as_fd().try_clone_to_owned()?;
    let path = pad.path.clone();
    let grab_path = pad.path.clone();
    handle
        .insert_source(
            Generic::new(fd, Interest::READ, Mode::Level),
            move |_, _, state| {
                let Some(pad) = state.content.pads.iter_mut().find(|pad| pad.path == path) else {
                    return Ok(PostAction::Remove);
                };
                let inputs = pad.read();
                if pad.is_gone() {
                    // Close both descriptors of the controller right now
                    // (the pad's, and this source's, which `Remove` drops):
                    // holding a gone device open until the overlay closes
                    // is what lets its driver unload under it, and also
                    // makes this level-triggered source fire non-stop.
                    state.content.pads.retain(|pad| pad.path != path);
                    return Ok(PostAction::Remove);
                }
                for input in inputs {
                    state.pad_input(input);
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|err| anyhow!("cannot watch a controller: {}", err.error))?;
    handle
        .insert_source(
            Timer::from_duration(input::GRAB_WAIT.saturating_sub(pad.age())),
            move |_, &mut (), state| {
                if let Some(pad) = state
                    .content
                    .pads
                    .iter_mut()
                    .find(|pad| pad.path == grab_path)
                {
                    pad.try_grab();
                }
                TimeoutAction::Drop
            },
        )
        .map_err(|err| anyhow!("cannot start a timer: {}", err.error))?;
    Ok(())
}

/// Take the controllers when they are found (see `add_pads`).
fn wait_for_pads(
    handle: &LoopHandle<'static, State>,
    pads: Option<Channel<Vec<Pad>>>,
) -> Result<()> {
    if let Some(pads) = pads {
        handle
            .insert_source(pads, |event, &mut (), state| {
                if let channel::Event::Msg(pads) = event {
                    add_pads(state, pads);
                }
            })
            .map_err(|err| anyhow!("cannot wait for the controllers: {}", err.error))?;
    }
    Ok(())
}

/// Take the controllers that were found: watch them and keep them.
fn add_pads(state: &mut State, pads: Vec<Pad>) {
    for pad in pads {
        match watch_pad(&state.handle, &pad) {
            Ok(()) => state.content.pads.push(pad),
            Err(err) => log::warn!("{err:#}"),
        }
    }
}

/// How often, and how many times, the X11 keyboard grab is tried again while
/// another client holds the keyboard (a window manager shortcut being held).
const GRAB_RETRY: Duration = Duration::from_millis(50);
const GRAB_TRIES: u32 = 40;

/// Grab the keyboard on X11, trying again for a while if it is taken.
fn grab_keyboard(handle: &LoopHandle<'static, State>, window: xproto::Window) -> Result<()> {
    let mut tries = 0;
    handle
        .insert_source(Timer::immediate(), move |_, &mut (), state| {
            let Some(x11) = state.display.x11() else {
                return TimeoutAction::Drop;
            };
            if x11.grab_keyboard(window) {
                log::debug!("keyboard grabbed");
                return TimeoutAction::Drop;
            }
            tries += 1;
            if tries >= GRAB_TRIES {
                log::warn!("cannot grab the keyboard: keys follow the focus");
                return TimeoutAction::Drop;
            }
            TimeoutAction::ToDuration(GRAB_RETRY)
        })
        .map_err(|err| anyhow!("cannot start a timer: {}", err.error))?;
    Ok(())
}

/// Smooth start and end of the animations.
fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

impl State {
    fn progress(&self) -> f32 {
        let total = self.content.config.animation_ms;
        match self.started {
            Some(start) if total > 0 => {
                (start.elapsed().as_millis() as f32 / total as f32).clamp(0.0, 1.0)
            }
            Some(_) => 1.0,
            None => 0.0, // the animation has not started yet
        }
    }

    /// The dim: translucent black over the whole output, drawn straight into
    /// the buffer (no pixmap: it can be a 4K screen).
    fn draw_dim(&mut self) {
        if self.task.is_some() {
            self.draw_task();
            return;
        }
        if self.toast.is_some() {
            self.draw_toast();
            return;
        }
        // the keyboard leaves the game as it is: its layer only catches clicks
        let keyboard = self.content.osk;
        let alpha = if keyboard {
            0
        } else {
            (self.content.config.dim.clamp(0.0, 1.0) * 255.0).round() as u8
        };
        self.dim.set_opacity(
            &self.display,
            if keyboard {
                1.0
            } else {
                ease_out(self.progress())
            },
        );
        // premultiplied black: only the alpha byte (B, G, R, A in memory)
        self.dim.fill(&mut self.display, [0, 0, 0, alpha]);
    }

    /// Once the output size is known: create the panel and the clock.
    fn create_pieces(&mut self) {
        let (width, height) = self.dim.size;
        if self.task.is_some() {
            self.create_task();
            return;
        }
        if self.toast.is_some() {
            self.start_toast();
            return;
        }
        if self.content.osk {
            self.create_osk((width, height));
            return;
        }
        let config = &self.content.config;
        let mut panel = Panel::new(
            &self.content.theme,
            (width, height),
            &mut self.content.fonts,
            &self.content.title,
            &self.content.subtitle,
            std::mem::take(&mut self.content.items),
        );
        panel.set_buttons(std::mem::take(&mut self.content.buttons));
        panel.set_icons(config.icons);
        panel.set_emblem(self.content.emblem);
        panel.set_row_scale(config.row_scale);
        if self.popup() {
            self.create_popup(panel);
            return;
        }
        panel.set_status_bar(self.status_bar());
        let (edge, other) = match config.side {
            Side::Right => (Anchor::RIGHT, Anchor::LEFT),
            Side::Left => (Anchor::LEFT, Anchor::RIGHT),
        };

        // hidden past its edge; it slides in (see animate)
        let piece = self.display.create_piece(Spec {
            anchor: Anchor::TOP | Anchor::BOTTOM | edge,
            size: (panel.width, 0),
            margin: edge_margin(config.side, -(panel.width as i32)),
            keyboard: self.content.take_keyboard,
            fade: true,
        });
        self.panel = Some((panel, piece));

        if config.clock.enabled && self.content.small_clock.is_none() {
            let free =
                width.saturating_sub(self.panel.as_ref().map_or(0, |(panel, _)| panel.width));
            let clock = Clock::new(
                &self.content.theme.title.font.path,
                height,
                self.content.clock_formats.clone(),
                self.content.locale,
                config.clock.color,
                // towards the edge of its corner: left when the menu is right
                match config.side {
                    Side::Right => cosmic_text::Align::Left,
                    Side::Left => cosmic_text::Align::Right,
                },
            );
            let margin = (height as f32 * CLOCK_MARGIN) as i32;
            let (vertical, top, bottom) = match config.clock.position {
                VerticalPosition::Top => (Anchor::TOP, margin, 0),
                VerticalPosition::Bottom => (Anchor::BOTTOM, 0, margin),
                VerticalPosition::Center => (Anchor::empty(), 0, 0),
            };
            let piece = self.display.create_piece(Spec {
                anchor: other | vertical,
                size: (free.max(1), clock.height()),
                margin: [top, 0, bottom, 0],
                keyboard: false,
                fade: true,
            });
            self.clock = Some((clock, piece));
            self.schedule_clock();
        }

        self.help = Some(Help::new(&self.content.theme, (width, height)));
        self.menu_help = Sub::new(&mut self.display, &self.dim, false, true);
        self.gather_controls();
        self.draw_menu_help();
        self.schedule_status();

        self.started = Some(Instant::now());
        self.handle
            .insert_source(Timer::from_duration(FRAME), |_, &mut (), state| {
                state.animate()
            })
            .ok();
    }

    /// Whether the overlay is the power options' popup.
    fn popup(&self) -> bool {
        self.content.power_options == PowerOptions::Popup
    }

    /// The power options' popup: the panel, as tall as its entries, in the
    /// middle of the screen; it fades in (see animate), with the help.
    fn create_popup(&mut self, mut panel: Panel) {
        let (width, height) = self.dim.size;
        panel.set_popup();
        let piece = self.display.create_piece(Spec {
            anchor: Anchor::empty(),
            size: (panel.width, panel.popup_height()),
            margin: [0; 4],
            keyboard: self.content.take_keyboard,
            fade: true,
        });
        self.panel = Some((panel, piece));
        self.help = Some(Help::new(&self.content.theme, (width, height)));
        self.menu_help = Sub::new(&mut self.display, &self.dim, false, true);
        self.draw_menu_help();
        self.started = Some(Instant::now());
        self.handle
            .insert_source(Timer::from_duration(FRAME), |_, &mut (), state| {
                state.animate()
            })
            .ok();
    }

    /// The on-screen keyboard: at the bottom, hidden below the screen's edge;
    /// it slides in (see animate), without a fade.
    fn create_osk(&mut self, screen: (u32, u32)) {
        let labels = Labels {
            accents: self.content.translator.text("osk-accents"),
        };
        let view = self.content.config.osk.view;
        let osk = Osk::new(&self.content.theme, screen, view, self.layout(), labels);
        let piece = self.display.create_piece(Spec {
            anchor: osk_anchor(view.top),
            size: (osk.width, osk.height),
            margin: osk_margin(view.top, -(osk.height as i32)),
            keyboard: false,
            fade: false,
        });
        self.osk = Some((osk, piece));
        self.started = Some(Instant::now());
        self.handle
            .insert_source(Timer::from_duration(FRAME), |_, &mut (), state| {
                state.animate()
            })
            .ok();
    }

    /// Change the on-screen keyboard's size or edge, keeping what the user
    /// has done on it.
    fn osk_set_view(&mut self, view: OskView) {
        let screen = self.dim.size;
        let t = ease_out(self.progress());
        let Some((osk, piece)) = self.osk.as_mut() else {
            return;
        };
        if view == osk.view {
            return;
        }
        let old_size = (osk.width, osk.height);
        *osk = osk.reshaped(&self.content.theme, screen, view);
        let size = (osk.width, osk.height);
        let margin = (-(osk.height as f32) * (1.0 - t)).round() as i32;
        piece.reshape(
            &self.display,
            osk_anchor(view.top),
            size,
            osk_margin(view.top, margin),
        );
        // Wayland says the new size with a configure; an edge change alone
        // (same size) may not bring one
        if size == old_size || matches!(self.display, Display::X11(_)) {
            piece.size = size;
            self.draw_osk();
        }
    }

    /// What the on-screen keyboard types: the layout `overlay.ini` names,
    /// else the compositor's, else the system's.
    fn layout(&self) -> Layout {
        let config = &self.content.config.osk;
        match &self.keymap {
            Some(layout) if !config.is_set() => layout.clone(),
            _ => Layout::load(config),
        }
    }

    fn draw_osk(&mut self) {
        if let Some((osk, piece)) = &mut self.osk {
            if piece.size.1 == 0 {
                return;
            }
            if piece.waits_for_frame() {
                trace!("defer", "piece=osk");
                self.late.osk = true;
                self.draw_late();
                return;
            }
            self.late.osk = false;
            if let Some(pixmap) = osk.render(&mut self.content.fonts) {
                if !piece.has_content() {
                    log::info!(
                        "keyboard shown {} ms after start",
                        self.content.launched.elapsed().as_millis()
                    );
                }
                piece.present(&mut self.display, &pixmap);
            }
        }
    }

    /// One animation frame: opacities and the panel's position.
    fn animate(&mut self) -> TimeoutAction {
        if self.closing.is_some() {
            return TimeoutAction::Drop;
        }
        let t = ease_out(self.progress());
        trace!("slide", "t={t:.3}");
        if let Some((osk, piece)) = &mut self.osk {
            let margin = (-(osk.height as f32) * (1.0 - t)).round() as i32;
            piece.set_margin(&self.display, osk_margin(osk.view.top, margin));
            piece.commit();
        }
        self.dim.set_opacity(&self.display, t);
        if let Some(help) = &self.menu_help {
            help.set_opacity(t);
            help.commit();
        }
        // a subsurface's state takes effect with its parent's
        self.dim.commit();
        let popup = self.popup();
        if let Some((panel, piece)) = &mut self.panel {
            // the popup only fades in; the side menu slides in too
            if !popup {
                let margin = (-(panel.width as f32) * (1.0 - t)).round() as i32;
                piece.set_margin(&self.display, edge_margin(self.content.config.side, margin));
            }
            piece.set_opacity(&self.display, t);
            piece.commit();
        }
        if let Some((_, piece)) = &self.clock {
            piece.set_opacity(&self.display, t);
            piece.commit();
        }
        if t >= 1.0 {
            TimeoutAction::Drop
        } else {
            TimeoutAction::ToDuration(FRAME)
        }
    }

    /// The on-screen keyboard slides back down, as quickly as it came up.
    fn slide_out(&mut self, event_loop: &mut EventLoop<'static, Self>) {
        let Some((height, top)) = self
            .osk
            .as_ref()
            .map(|(osk, _)| (osk.height as f32, osk.view.top))
        else {
            return;
        };
        self.save_osk_view();
        let total = self.content.config.animation_ms;
        let from = ease_out(self.progress());
        let start = Instant::now();
        self.closing = Some(start);
        if total == 0 {
            return;
        }
        loop {
            let elapsed = start.elapsed().as_millis() as f32 / total as f32;
            if elapsed >= 1.0 {
                break;
            }
            let t = from * (1.0 - ease_out(elapsed));
            if let Some((_, piece)) = &mut self.osk {
                let margin = (-height * (1.0 - t)).round() as i32;
                piece.set_margin(&self.display, osk_margin(top, margin));
                piece.commit();
            }
            self.display.flush();
            if event_loop.dispatch(Some(FRAME), self).is_err() {
                break;
            }
        }
    }

    /// Remember the on-screen keyboard's size and edge in the user's
    /// `overlay.ini`, if the user changed them (it is written only then).
    fn save_osk_view(&self) {
        let Some((osk, _)) = &self.osk else {
            return;
        };
        if osk.view == self.content.config.osk.view {
            return;
        }
        let Some(dir) = paths::config_dirs().pop() else {
            return;
        };
        if let Err(err) = config::save_osk_view(&dir, osk.view) {
            log::warn!("cannot save the keyboard's size: {err:#}");
        }
    }

    /// Redraw the clock at the start of every second.
    fn schedule_clock(&mut self) {
        let until_next = 1000 - u64::from(Local::now().nanosecond() / 1_000_000).min(999);
        self.handle
            .insert_source(
                Timer::from_duration(Duration::from_millis(until_next)),
                |_, &mut (), state| {
                    state.draw_clock();
                    let until_next =
                        1000 - u64::from(Local::now().nanosecond() / 1_000_000).min(999);
                    TimeoutAction::ToDuration(Duration::from_millis(until_next))
                },
            )
            .ok();
    }

    fn draw_panel(&mut self) {
        self.watch_tooltip();
        if let Some((panel, piece)) = &mut self.panel {
            if piece.size.1 == 0 {
                return;
            }
            if piece.waits_for_frame() {
                trace!("defer", "piece=panel");
                self.late.panel = true;
                self.draw_late();
                return;
            }
            self.late.panel = false;
            let last = self.frames.last.take();
            let started = Instant::now();
            if let Some(pixmap) = panel.render(&mut self.content.fonts, piece.size.1, last) {
                if !piece.has_content() {
                    log::debug!(
                        "menu shown {} ms after start",
                        self.content.launched.elapsed().as_millis()
                    );
                }
                let drawn = Instant::now();
                piece.present(&mut self.display, &pixmap);
                self.frames.stats.add(drawn - started, drawn.elapsed());
                trace!(
                    "draw",
                    "piece=panel render={:.3} present={:.3}",
                    (drawn - started).as_secs_f64() * 1000.0,
                    drawn.elapsed().as_secs_f64() * 1000.0
                );
                self.frames.last = Some(pixmap);
            }
        }
    }

    /// Draw the panel and the keyboard if they were put off, once the
    /// compositor has had the time to show their last frame (see [`Late`]).
    fn draw_late(&mut self) {
        if self.late.timer.is_some() {
            return;
        }
        let token = self.handle.insert_source(
            Timer::from_duration(self.late_wait()),
            |_, &mut (), state| {
                if state.late.panel {
                    trace!("timeout", "piece=panel");
                    state.draw_panel();
                    if !state.late.panel {
                        state.frames.stats.forced += 1;
                    }
                }
                if state.late.osk {
                    trace!("timeout", "piece=osk");
                    state.draw_osk();
                }
                if state.late.task {
                    trace!("timeout", "piece=task");
                    state.draw_task();
                }
                if state.late.panel || state.late.osk || state.late.task {
                    TimeoutAction::ToDuration(state.late_wait())
                } else {
                    state.late.timer = None;
                    TimeoutAction::Drop
                }
            },
        );
        self.late.timer = token.ok();
    }

    /// How long until a piece put off may be drawn (the soonest, none being
    /// at least a millisecond: no timer spinning).
    fn late_wait(&self) -> Duration {
        let wait = |late: bool, piece: Option<&Piece>| {
            late.then(|| piece.and_then(Piece::frame_wait).unwrap_or_default())
        };
        [
            wait(self.late.panel, self.panel.as_ref().map(|(_, piece)| piece)),
            wait(self.late.osk, self.osk.as_ref().map(|(_, piece)| piece)),
            wait(self.late.task, Some(&self.dim)),
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(FRAME_WAIT)
        .max(Duration::from_millis(1))
    }

    /// A round button highlighted: its function shows after a while;
    /// anything else highlighted hides it.
    fn watch_tooltip(&mut self) {
        let Some((panel, _)) = self.panel.as_mut() else {
            return;
        };
        let button = panel.highlighted_button();
        if self.tooltip.map(|(index, _)| index) == button {
            return;
        }
        if let Some((_, token)) = self.tooltip.take() {
            self.handle.remove(token);
        }
        panel.set_tooltip(None);
        let Some(index) = button else {
            return;
        };
        let token = self.handle.insert_source(
            Timer::from_duration(TOOLTIP_DELAY),
            move |_, &mut (), state| {
                let shown = state
                    .panel
                    .as_mut()
                    .is_some_and(|(panel, _)| panel.set_tooltip(Some(index)));
                if shown {
                    state.draw_panel();
                }
                TimeoutAction::Drop
            },
        );
        match token {
            Ok(token) => self.tooltip = Some((index, token)),
            Err(err) => log::debug!("no tooltip timer: {}", err.error),
        }
    }

    fn draw_clock(&mut self) {
        if let Some((clock, piece)) = &mut self.clock {
            if piece.size.0 == 0 {
                return;
            }
            let started = trace::now();
            if let Some(pixmap) = clock.render(&mut self.content.fonts, piece.size.0, &Local::now())
            {
                let drawn = trace::now();
                piece.present(&mut self.display, &pixmap);
                trace!(
                    "draw",
                    "piece=clock render={:.3} present={:.3}",
                    drawn - started,
                    trace::now() - drawn
                );
            }
        }
    }

    /// The menu's help prompts, as ES's menus have them, in the part of the
    /// screen the panel leaves free.
    fn draw_menu_help(&mut self) {
        let (Some(help), Some(sub), Some((panel, _))) = (
            self.help.as_mut(),
            self.menu_help.as_mut(),
            self.panel.as_ref(),
        ) else {
            return;
        };
        // the same prompts as shown: nothing to draw again
        let focus = Focus::of(panel);
        let audio = self.audio.as_ref().is_some_and(|hub| hub.lists_devices());
        let quit = panel.quit_action().is_some();
        let shown = (panel.page_open(), focus, audio, quit);
        if self.menu_help_shown == Some(shown) {
            return;
        }
        self.menu_help_shown = Some(shown);
        let texts = &self.content.translator;
        let prompt = |icon: &str, key: &str| Prompt {
            icon: icon.to_owned(),
            label: texts.text(key),
        };
        let back = if panel.page_open() || self.content.power_options == PowerOptions::Popup {
            "help-back"
        } else {
            "help-close"
        };
        let mut prompts = match focus {
            Focus::Button | Focus::Quit => vec![prompt("left/right", "help-choose")],
            Focus::Page(Shows::Text) => vec![prompt("up/down", "help-scroll")],
            Focus::Item | Focus::Slider | Focus::Volume | Focus::Page(Shows::Rows) => {
                vec![prompt("up/down", "help-choose")]
            }
        };
        match focus {
            Focus::Slider => prompts.push(prompt("left/right", "help-adjust")),
            Focus::Volume => {
                prompts.push(prompt("left/right", "help-adjust"));
                prompts.push(prompt(help.ok(), "help-mute"));
                if audio {
                    prompts.push(prompt("x", "help-audio"));
                }
            }
            Focus::Item => prompts.push(prompt(help.ok(), "help-select")),
            Focus::Button => {
                prompts.push(prompt(help.ok(), "help-select"));
                if quit {
                    prompts.push(prompt("x", "help-quit"));
                }
            }
            Focus::Quit => {
                prompts.push(prompt(help.ok(), "help-select"));
                prompts.push(prompt(help.ok(), "help-hold-unsaved"));
                prompts.push(prompt("x", "help-quit"));
            }
            Focus::Page(_) => {}
        }
        prompts.push(prompt(help.back(), back));
        let screen_width = self.dim.size.0 as f32;
        let free = screen_width - panel.width as f32 - help.left() * 2.0;
        match help.render(&mut self.content.fonts, &prompts, free, None) {
            Some(pixmap) => {
                let (mut x, y) = help.place(pixmap.width());
                if self.content.config.side == Side::Left {
                    x += panel.width as i32;
                }
                sub.move_to(x, y);
                sub.show_pixmap(&mut self.display, &pixmap, &self.dim);
            }
            None => sub.hide(),
        }
        sub.commit();
        self.dim.commit();
    }

    /// Show the disc in the drive and the tray, and fit the disc entries to
    /// them (open or close the tray; changing the disc needs it open).
    fn refresh_discs(&mut self) {
        let Some(discs) = self.content.emulator.discs() else {
            return;
        };
        let Some((panel, _)) = self.panel.as_mut() else {
            return;
        };
        let texts = &self.content.translator;
        // a single disc: only whether the tray is open
        let mut parts = Vec::new();
        if discs.count > 1 {
            parts.push(texts.text_args(
                "disc-status",
                &[
                    ("current", i64::from(discs.current)),
                    ("count", i64::from(discs.count)),
                ],
            ));
        }
        if discs.tray_open {
            parts.push(texts.text("disc-tray-open"));
        }
        // "Tray open" on its own starts the line
        let status = (!parts.is_empty()).then(|| {
            let line = parts.join(" · ");
            let mut chars = line.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        });
        panel.set_status(status);
        let tray = if discs.tray_open {
            "menu-close-tray"
        } else {
            "menu-open-tray"
        };
        panel.set_entry(
            MenuAction::Emulator(EmuAction::DiscTray),
            Some(&texts.text(tray)),
            true,
        );
        for action in [EmuAction::NextDisc, EmuAction::PrevDisc] {
            panel.set_entry(MenuAction::Emulator(action), None, discs.allows(action));
        }
    }

    /// The status line as it is now.
    fn status_bar(&self) -> StatusBar {
        let time = self
            .content
            .small_clock
            .as_ref()
            .filter(|_| self.content.config.clock.enabled)
            .map(|format| {
                Local::now()
                    .format_localized(format, self.content.locale)
                    .to_string()
            });
        StatusBar {
            play_time: self
                .content
                .play
                .map(|clock| clock.text(&self.content.translator)),
            time,
            status: Status::read(),
            battery_percent: self.content.battery_percent,
        }
    }

    /// Read the status line again every second (the time, the network, the
    /// battery), drawing the panel when something changed.
    fn schedule_status(&mut self) {
        self.handle
            .insert_source(Timer::from_duration(STATUS_EVERY), |_, &mut (), state| {
                let bar = state.status_bar();
                let changed = state
                    .panel
                    .as_mut()
                    .is_some_and(|(panel, _)| panel.set_status_bar(bar));
                if changed {
                    state.draw_panel();
                }
                TimeoutAction::ToDuration(STATUS_EVERY)
            })
            .ok();
    }

    /// The sliders, before the panel shows for the first time: what the
    /// threads found by now (waiting a little for the volume, which takes
    /// a few milliseconds), the brightness when the primary screen is known;
    /// what comes later is added as it comes.
    fn gather_controls(&mut self) {
        let Some(controls) = self.controls.take() else {
            return;
        };
        let deadline = Instant::now() + CONTROLS_WAIT;
        let mut volume = false;
        while Instant::now() < deadline && !volume {
            match controls.try_recv() {
                Ok(msg) => {
                    volume |= matches!(&msg, Msg::Found(found) if found.kind == SliderKind::Volume);
                    self.message(msg);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
            }
        }
        // one screen on: it is the primary one
        if !self.content.screens.ambiguous() {
            self.settle_brightness(None);
        }
        self.handle
            .insert_source(controls, |event, &mut (), state| {
                if let channel::Event::Msg(msg) = event {
                    state.message(msg);
                }
            })
            .ok();
        // the primary screen never told: no slider
        self.handle
            .insert_source(Timer::from_duration(PRIMARY_WAIT), |_, &mut (), state| {
                state.settle_brightness(None);
                TimeoutAction::Drop
            })
            .ok();
    }

    /// What a thread found.
    fn message(&mut self, msg: Msg) {
        match msg {
            Msg::Found(found) => self.slider_found(found),
            Msg::Primary(primary) => self.settle_brightness(primary.as_deref()),
            Msg::Volume(change) => self.volume_changed(change),
            Msg::Audio(hub) => {
                self.audio = Some(hub);
                self.draw_menu_help();
            }
            Msg::Devices(snapshot) => self.devices_changed(snapshot),
            Msg::Performance(current) => {
                if let Some(performance) = self.content.performance.as_mut() {
                    performance.settled(current);
                    self.show_power(None);
                }
            }
        }
    }

    /// The volume was changed from outside (volume keys, another mixer, a
    /// new default output): show it, unless a change from here is on its way.
    fn volume_changed(&mut self, change: VolumeChange) {
        let current = self
            .setters
            .iter()
            .find(|setter| setter.kind() == SliderKind::Volume)
            .is_some_and(|setter| setter.generation() == change.generation);
        if !current {
            return;
        }
        if let Some((panel, _)) = self.panel.as_mut() {
            let label = slider_label(&self.content.translator, SliderKind::Volume);
            panel.set_slider(SliderKind::Volume, &label, change.value, change.muted);
            self.draw_panel();
        }
    }

    /// The outputs and profiles changed while the audio page is open.
    fn devices_changed(&mut self, snapshot: Snapshot) {
        self.devices = Some(snapshot);
        self.show_devices(None);
    }

    /// Show the outputs and profiles on the audio page, when it is open;
    /// `select` is the row to select (the one selected by default).
    fn show_devices(&mut self, select: Option<usize>) {
        if self.list != Some(ListKind::Audio) {
            return;
        }
        let (page, rows) = AudioMenu::new(&self.content.translator).page(self.devices.as_ref());
        let Some((panel, _)) = self.panel.as_mut() else {
            return;
        };
        // the same choice stays selected when the rows move
        let select = select.or_else(|| {
            let wanted = panel
                .selected_row()
                .and_then(|row| self.audio_rows.get(row))?;
            wanted
                .as_ref()
                .and_then(|wanted| rows.iter().position(|row| row.as_ref() == Some(wanted)))
        });
        if panel.update_list(page, select) {
            self.audio_rows = rows;
            self.draw_panel();
            self.draw_menu_help();
        }
    }

    /// Show the audio page (X on the volume, F2): where the sound goes and
    /// how its card is used.
    fn open_audio(&mut self) {
        let Some(hub) = self.audio.as_ref().filter(|hub| hub.lists_devices()) else {
            log::info!("the audio page is not available: no way to follow the sound server");
            return;
        };
        let Some((panel, _)) = self.panel.as_mut() else {
            return;
        };
        if panel.page_open() {
            return;
        }
        hub.watch_devices(true);
        let (page, rows) = AudioMenu::new(&self.content.translator).page(self.devices.as_ref());
        self.audio_rows = rows;
        self.list = Some(ListKind::Audio);
        panel.open_list(page);
        self.draw_panel();
        self.draw_menu_help();
    }

    /// A row of the audio page was chosen.
    fn choose_audio(&mut self, row: usize) {
        let Some(action) = self.audio_rows.get(row).cloned().flatten() else {
            return;
        };
        let (Some(hub), Some(snapshot)) = (self.audio.as_ref(), self.devices.as_mut()) else {
            return;
        };
        if snapshot.is_current(&action) {
            return;
        }
        // shown at once; the sound server's word follows (and corrects it)
        snapshot.apply(&action);
        hub.apply(action);
        self.show_devices(Some(row));
    }

    /// Show the System page: the power options' row, the update outside
    /// games, a Nintendo Switch's performance profiles. With nothing but the
    /// power options, their popup at once.
    fn open_power(&mut self) {
        if self.content.power.is_empty() && self.content.performance.is_none() {
            if self.content.power_options == PowerOptions::Row {
                self.outcome = Some(Outcome::PowerOptions);
            }
            return;
        }
        let Some((panel, _)) = self.panel.as_mut() else {
            return;
        };
        if panel.page_open() {
            return;
        }
        let (page, rows) = power::page(
            &self.content.translator,
            self.content.power_options == PowerOptions::Row,
            &self.content.power,
            self.content.performance.as_ref(),
        );
        self.power_rows = rows;
        self.list = Some(ListKind::Power);
        panel.open_list(page);
        self.draw_panel();
        self.draw_menu_help();
    }

    /// Show the power page again, when it is open (the profile in use
    /// changed); `select` is the row to select (else the same one).
    fn show_power(&mut self, select: Option<usize>) {
        if self.list != Some(ListKind::Power) {
            return;
        }
        let (page, rows) = power::page(
            &self.content.translator,
            self.content.power_options == PowerOptions::Row,
            &self.content.power,
            self.content.performance.as_ref(),
        );
        let Some((panel, _)) = self.panel.as_mut() else {
            return;
        };
        let select = select.or_else(|| panel.selected_row());
        if panel.update_list(page, select) {
            self.power_rows = rows;
            self.draw_panel();
            self.draw_menu_help();
        }
    }

    /// A row of the power page was chosen: an action closes the overlay, a
    /// profile is changed to.
    fn choose_power(&mut self, row: usize) {
        match self.power_rows.get(row).copied().flatten() {
            Some(PowerRow::Options) => self.outcome = Some(Outcome::PowerOptions),
            Some(PowerRow::Action(action)) => self.outcome = Some(Outcome::Power(action)),
            Some(PowerRow::Mode(id)) => {
                let changed = self
                    .content
                    .performance
                    .as_mut()
                    .is_some_and(|performance| performance.choose(id));
                if changed {
                    self.show_power(Some(row));
                }
            }
            None => {}
        }
    }

    /// Show the game's page.
    fn open_info(&mut self) {
        let (Some((panel, _)), Some(sheet)) = (self.panel.as_mut(), self.content.info.as_ref())
        else {
            return;
        };
        if !panel.page_open() {
            panel.open_info(&mut self.content.fonts, sheet);
            self.draw_panel();
            self.draw_menu_help();
        }
    }

    /// Show what the game's pad-to-keyboard profile does.
    fn open_controls(&mut self) {
        let Some((panel, _)) = self.panel.as_mut() else {
            return;
        };
        if !panel.page_open() {
            let title = self.content.translator.text("menu-controls");
            panel.open_controls(title, self.content.mappings.clone());
            self.draw_panel();
            self.draw_menu_help();
        }
    }

    /// A row of the open list page was chosen.
    fn choose_row(&mut self, row: usize) {
        match self.list {
            Some(ListKind::Audio) => self.choose_audio(row),
            Some(ListKind::Power) => self.choose_power(row),
            None => {}
        }
    }

    /// The overlay is on an output: on a Wayland compositor without a
    /// primary screen (not KDE's), that is the one in use.
    fn entered(&mut self, output: &wl_output::WlOutput) {
        if brightness::primary_known() {
            return;
        }
        let name = self
            .display
            .wl()
            .output_state
            .info(output)
            .and_then(|info| info.name);
        if name.is_some() {
            self.settle_brightness(name.as_deref());
        }
    }

    /// Add the brightness slider when the primary screen (`primary`: its
    /// output, when more than one is on) is a built-in one, once.
    fn settle_brightness(&mut self, primary: Option<&str>) {
        if self.brightness_settled {
            return;
        }
        self.brightness_settled = true;
        if let Some(found) = self
            .content
            .screens
            .resolve(primary)
            .and_then(|screen| Found::new(Control::Brightness(screen), None))
        {
            self.slider_found(found);
        }
    }

    /// A slider's control was found and read: add it to the menu.
    fn slider_found(&mut self, found: Found) {
        let Found {
            kind,
            value,
            muted,
            setter,
        } = found;
        // found again (should it be): the newer one
        self.setters.retain(|known| known.kind() != kind);
        self.setters.push(setter);
        // (the threads' findings come once the panel is there)
        if let Some((panel, _)) = self.panel.as_mut() {
            let label = slider_label(&self.content.translator, kind);
            panel.set_slider(kind, &label, value, muted);
            self.draw_panel();
            self.draw_menu_help();
        }
    }

    /// Mute or unmute the volume (A, Enter or a click on its slider, the
    /// mute key): false when there is no slider.
    fn toggle_mute(&mut self) -> bool {
        let Some(muted) = self
            .panel
            .as_mut()
            .and_then(|(panel, _)| panel.toggle_mute())
        else {
            return false;
        };
        self.draw_panel();
        if let Some(setter) = self
            .setters
            .iter()
            .find(|setter| setter.kind() == SliderKind::Volume)
        {
            setter.mute(muted);
        }
        true
    }

    /// A volume key: the menu's slider moves (or mutes) with it, and sets
    /// the volume; with no slider (the on-screen keyboard, an installation),
    /// the volume changes as outside the overlay, without a toast.
    fn volume_key(&mut self, key: volume::Key) {
        let handled = match key {
            volume::Key::Mute => self.toggle_mute(),
            volume::Key::Up | volume::Key::Down => {
                let delta = if key == volume::Key::Up { STEP } else { -STEP };
                let change = self
                    .panel
                    .as_mut()
                    .and_then(|(panel, _)| panel.adjust_volume(delta));
                let moved = change.is_some();
                self.slid(change);
                moved
            }
        };
        if !handled {
            let runtime_dir = paths::runtime_dir();
            std::thread::spawn(move || {
                if let Err(err) = volume::press(key, &runtime_dir) {
                    log::warn!("{err:#}");
                }
            });
        }
    }

    /// A slider moved: show it and apply it.
    fn slid(&mut self, change: Option<(SliderKind, f32)>) {
        let Some((kind, value)) = change else {
            return;
        };
        self.draw_panel();
        if let Some(setter) = self.setters.iter().find(|setter| setter.kind() == kind) {
            setter.set(value);
        }
    }

    /// Do what an entry (or a button) asks.
    fn choose(&mut self, target: Target) {
        let action = self
            .panel
            .as_ref()
            .and_then(|(panel, _)| panel.action(target));
        self.activate(action);
    }

    fn activate(&mut self, action: Option<MenuAction>) {
        if action.is_some_and(|action| !matches!(action, MenuAction::Slider(_))) {
            self.sounds.play(Sound::Select);
        }
        self.outcome = match action {
            // e.g. an empty slot to load; Left/Right or the mouse change a slider
            None | Some(MenuAction::Slider(SliderKind::Brightness)) => return,
            Some(MenuAction::Slider(SliderKind::Volume)) => {
                self.toggle_mute();
                return;
            }
            Some(MenuAction::States(mode)) => {
                self.open_states(mode);
                return;
            }
            Some(MenuAction::Choice(row)) => {
                self.choose_row(row);
                return;
            }
            Some(MenuAction::Power) => {
                self.open_power();
                return;
            }
            Some(MenuAction::PowerOption(action)) => Some(Outcome::Power(action)),
            Some(MenuAction::Info) => {
                self.open_info();
                return;
            }
            Some(MenuAction::Controls) => {
                self.open_controls();
                return;
            }
            Some(MenuAction::Achievements) => {
                self.open_achievements();
                return;
            }
            Some(MenuAction::Manual) => {
                self.open_manual();
                return;
            }
            Some(MenuAction::Continue) => Some(Outcome::Back),
            // tapped, it saves and quits; held down, it quits without saving
            // (see `QUIT_HOLD`); a click is let go here
            Some(MenuAction::Quit { autosave: true }) => {
                if self.quit_hold.is_some() {
                    self.let_go_quit();
                } else {
                    self.start_quit_hold();
                }
                return;
            }
            Some(MenuAction::Quit { autosave: false }) => Some(Outcome::Quit),
            // disc changes are done with the menu open, which shows the result
            Some(MenuAction::Emulator(action)) if self.content.emulator.in_place(action) => {
                if self.content.emulator.perform_now(action) {
                    self.refresh_discs();
                    self.draw_panel();
                }
                return;
            }
            Some(MenuAction::Emulator(action)) => Some(Outcome::Request(Request::Action(action))),
            Some(MenuAction::Slot(StateMode::Save, slot)) => {
                Some(Outcome::Request(Request::SaveState(slot)))
            }
            Some(MenuAction::Slot(StateMode::Load, slot)) => {
                Some(Outcome::Request(Request::LoadState(slot)))
            }
        };
    }

    /// X on a round button, as Home then X closes a game on Nintendo's
    /// consoles: what a tap of Quit does (saving first when it saves), at
    /// once; holding it does nothing more.
    fn quit_at_once(&mut self) {
        let Some(MenuAction::Quit { autosave }) = self
            .panel
            .as_ref()
            .and_then(|(panel, _)| panel.quit_action())
        else {
            return;
        };
        self.stop_quit_hold();
        self.sounds.play(Sound::Select);
        self.outcome = Some(if autosave {
            Outcome::SaveAndQuit
        } else {
            Outcome::Quit
        });
    }

    /// Quit went down: held past a tap, its ring fills, and once full it
    /// quits without saving, without waiting for it to be let go.
    fn start_quit_hold(&mut self) {
        if self.quit_hold.is_some() {
            return;
        }
        let timer = self
            .handle
            .insert_source(Timer::from_duration(HOLD_FRAME), |_, &mut (), state| {
                state.quit_hold_tick()
            });
        match timer {
            Ok(timer) => self.quit_hold = Some((Instant::now(), timer)),
            // no ring: a press is a tap
            Err(err) => {
                log::debug!("no hold timer: {}", err.error);
                self.outcome = Some(Outcome::SaveAndQuit);
            }
        }
    }

    fn quit_hold_tick(&mut self) -> TimeoutAction {
        let Some((since, _)) = self.quit_hold else {
            return TimeoutAction::Drop;
        };
        let held = since.elapsed();
        if held >= QUIT_HOLD {
            self.quit_hold = None;
            if self.outcome.is_none() {
                self.sounds.play(Sound::Select);
                self.outcome = Some(Outcome::QuitUnsaved);
            }
            return TimeoutAction::Drop;
        }
        let ring = held
            .checked_sub(TAP_MAX)
            .map(|filling| filling.as_secs_f32() / QUIT_HOLD.saturating_sub(TAP_MAX).as_secs_f32());
        if let Some((panel, _)) = self.panel.as_mut()
            && panel.set_hold(ring)
        {
            self.draw_panel();
        }
        TimeoutAction::ToDuration(HOLD_FRAME)
    }

    /// Quit let go before its ring is full: a tap saves and quits, a longer
    /// press does nothing.
    fn let_go_quit(&mut self) {
        let tapped = self
            .quit_hold
            .is_some_and(|(since, _)| since.elapsed() <= TAP_MAX);
        self.stop_quit_hold();
        if tapped {
            self.outcome = Some(Outcome::SaveAndQuit);
        }
    }

    /// Quit let go (or something else pressed): its ring empties.
    fn stop_quit_hold(&mut self) {
        let Some((_, timer)) = self.quit_hold.take() else {
            return;
        };
        self.handle.remove(timer);
        if let Some((panel, _)) = self.panel.as_mut()
            && panel.set_hold(None)
        {
            self.draw_panel();
        }
    }

    /// Show the save or load page, with what each slot holds now.
    fn open_states(&mut self, mode: StateMode) {
        let Some(menu) = &self.content.states else {
            return;
        };
        let page = menu.page(mode);
        if let Some((panel, _)) = self.panel.as_mut() {
            panel.open_page(page);
            self.draw_panel();
            self.draw_menu_help();
        }
    }

    /// Back: from a save state page to the main entries, else close.
    fn back(&mut self) {
        self.sounds.play(Sound::Back);
        let closed_page = self
            .panel
            .as_mut()
            .is_some_and(|(panel, _)| panel.close_page());
        if closed_page {
            if self.list.take() == Some(ListKind::Audio)
                && let Some(hub) = &self.audio
            {
                hub.watch_devices(false);
            }
            self.devices = None;
            self.draw_panel();
            self.draw_menu_help();
        } else {
            self.outcome = Some(Outcome::Back);
        }
    }

    /// A press or release on a controller: a held direction repeats, as a
    /// held key does (the compositor repeats the keyboard's).
    fn pad_input(&mut self, input: Input) {
        let repeats = matches!(input.nav, Nav::Up | Nav::Down | Nav::Left | Nav::Right)
            || (self.stick_active() && matches!(input.nav, Nav::StickUp | Nav::StickDown))
            || self.osk_repeats(input.nav)
            || (self.manual_is_open() && matches!(input.nav, Nav::PrevPage | Nav::NextPage));
        if repeats && (input.pressed || self.repeat.is_some_and(|(nav, _)| nav == input.nav)) {
            if let Some((_, token)) = self.repeat.take() {
                self.handle.remove(token);
            }
            if input.pressed {
                let nav = input.nav;
                let token = self.handle.insert_source(
                    Timer::from_duration(REPEAT_DELAY),
                    move |_, &mut (), state| {
                        state.input(Input::press(nav));
                        TimeoutAction::ToDuration(REPEAT_INTERVAL)
                    },
                );
                match token {
                    Ok(token) => self.repeat = Some((nav, token)),
                    Err(err) => log::debug!("no repeat timer: {}", err.error),
                }
            }
        }
        self.input(input);
    }

    /// Whether the right stick does something now: it sizes the on-screen
    /// keyboard, and sets the menu's volume when ES's option for that is on,
    /// except in the pages (the slots, the audio devices) and the manual.
    fn stick_active(&self) -> bool {
        self.osk.is_some()
            || (self.task.is_none()
                && !self.manual_is_open()
                && self.stick_volume
                && self
                    .panel
                    .as_ref()
                    .is_some_and(|(panel, _)| !panel.page_open()))
    }

    /// Stop the repeat of `nav`, if it is the one repeating.
    fn stop_repeat(&mut self, nav: Nav) {
        if let Some((_, token)) = self.repeat.take_if(|(repeating, _)| *repeating == nav) {
            self.handle.remove(token);
        }
    }

    /// A press or release, from a controller or the keyboard.
    fn input(&mut self, input: Input) {
        // the volume keys, whatever is open (the keyboard repeats them)
        if let Some(key) = volume_key(input.nav) {
            if input.pressed {
                self.volume_key(key);
            }
            return;
        }
        // Quit held: let go, see `let_go_quit`; anything else pressed, it
        // does nothing
        if self.quit_hold.is_some() {
            if input.nav == Nav::Confirm && !input.pressed {
                self.let_go_quit();
            } else if input.pressed {
                self.stop_quit_hold();
            }
            return;
        }
        if self.task.is_some() {
            self.task_input(input);
            return;
        }
        if self.manual_is_open() {
            self.manual_input(input);
        } else if input.pressed {
            self.navigate(input.nav);
        }
    }

    /// A press on the menu.
    fn navigate(&mut self, nav: Nav) {
        if self.osk.is_some() {
            self.osk_navigate(nav);
            return;
        }
        match nav {
            Nav::Up | Nav::Down => {
                let delta = if nav == Nav::Up { -1 } else { 1 };
                let moved = self
                    .panel
                    .as_mut()
                    .is_some_and(|(panel, _)| panel.move_selection(delta));
                if moved {
                    self.sounds.play(Sound::Scroll);
                    self.draw_panel();
                    self.draw_menu_help();
                }
            }
            Nav::Left | Nav::Right => {
                let Some((panel, _)) = self.panel.as_mut() else {
                    return;
                };
                let sign = if nav == Nav::Left { -1 } else { 1 };
                if panel.move_button(sign) {
                    self.sounds.play(Sound::Scroll);
                    self.draw_panel();
                    self.draw_menu_help();
                } else {
                    let change = panel.adjust(sign as f32 * STEP);
                    self.slid(change);
                }
            }
            Nav::Confirm => {
                let action = self
                    .panel
                    .as_ref()
                    .and_then(|(panel, _)| panel.selected_action());
                self.activate(action);
            }
            Nav::Back => self.back(),
            // X on the volume, F2 anywhere: the audio page; X on a round
            // button: the game closed at once
            Nav::Options => match self.panel.as_ref().map(|(panel, _)| Focus::of(panel)) {
                Some(Focus::Volume) => self.open_audio(),
                Some(Focus::Button | Focus::Quit) => self.quit_at_once(),
                _ => {}
            },
            Nav::Audio => self.open_audio(),
            // the volume, wherever the selection is; a page that opened with
            // the stick held takes no more of it
            Nav::StickUp | Nav::StickDown => {
                if self.stick_active() {
                    let delta = if nav == Nav::StickUp { STEP } else { -STEP };
                    let change = self
                        .panel
                        .as_mut()
                        .and_then(|(panel, _)| panel.adjust_volume(delta));
                    self.slid(change);
                } else {
                    self.stop_repeat(nav);
                }
            }
            // (the volume keys are handled before, see `input`)
            Nav::Backspace
            | Nav::Space
            | Nav::Enter
            | Nav::Flip
            | Nav::VolumeUp
            | Nav::VolumeDown
            | Nav::Mute => {}
            // the shortcut that opened the overlay, again: back to the game
            Nav::Close => {
                self.sounds.play(Sound::Back);
                self.outcome = Some(Outcome::Back);
            }
            // R1 (Page Down): to the buttons and sliders and back; L1
            // (Page Up): back to the entries
            Nav::ZoomIn | Nav::ZoomOut | Nav::PrevPage | Nav::NextPage => {
                let moved = self.panel.as_mut().is_some_and(|(panel, _)| match nav {
                    Nav::ZoomIn => panel.toggle_footer(),
                    Nav::NextPage => panel.go_to_footer(),
                    _ => panel.go_to_list(),
                });
                if moved {
                    self.sounds.play(Sound::Scroll);
                    self.draw_panel();
                    self.draw_menu_help();
                }
            }
        }
    }
}

impl State {
    /// A press on the on-screen keyboard from a controller or the keyboard.
    fn osk_navigate(&mut self, nav: Nav) {
        let Some((osk, _)) = self.osk.as_mut() else {
            return;
        };
        let view = osk.view;
        let key = match nav {
            // the right stick: up makes the keyboard bigger; R3: the other edge
            Nav::StickUp => {
                self.osk_set_view(view.resized(OSK_STEP));
                return;
            }
            Nav::StickDown => {
                self.osk_set_view(view.resized(-OSK_STEP));
                return;
            }
            Nav::Flip => {
                self.osk_set_view(view.flipped());
                return;
            }
            Nav::Up | Nav::Down | Nav::Left | Nav::Right => {
                let direction = match nav {
                    Nav::Up => Direction::Up,
                    Nav::Down => Direction::Down,
                    Nav::Left => Direction::Left,
                    _ => Direction::Right,
                };
                if osk.move_selection(direction) {
                    self.draw_osk();
                }
                return;
            }
            Nav::Confirm => Some(osk.selected()),
            Nav::Backspace => osk.index_of(OskAction::Backspace),
            Nav::Space => osk.index_of(OskAction::Space),
            Nav::Enter => osk.index_of(OskAction::Enter),
            // the shoulders move the cursor, the triggers are symbols and shift
            Nav::ZoomOut => osk.index_of(OskAction::CursorLeft),
            Nav::ZoomIn => osk.index_of(OskAction::CursorRight),
            Nav::PrevPage => osk.index_of(OskAction::Symbols),
            Nav::NextPage => osk.index_of(OskAction::Shift),
            Nav::Options => osk.index_of(OskAction::Accents),
            Nav::Back | Nav::Close => {
                self.outcome = Some(Outcome::Back);
                return;
            }
            Nav::Audio | Nav::VolumeUp | Nav::VolumeDown | Nav::Mute => None,
        };
        if let Some(key) = key {
            self.osk_activate(key);
        }
    }

    /// Whether holding this button on the on-screen keyboard repeats: the
    /// keys that type do, the ones that switch something do not.
    fn osk_repeats(&self, nav: Nav) -> bool {
        let Some((osk, _)) = &self.osk else {
            return false;
        };
        match nav {
            Nav::Backspace
            | Nav::Space
            | Nav::Enter
            | Nav::ZoomOut
            | Nav::ZoomIn
            | Nav::StickUp
            | Nav::StickDown => true,
            Nav::Confirm => osk.types(osk.selected()),
            _ => false,
        }
    }

    /// Press a key of the on-screen keyboard.
    fn osk_activate(&mut self, key: usize) {
        let Some((osk, _)) = self.osk.as_mut() else {
            return;
        };
        let activation = osk.activate(key);
        if !activation.taps.is_empty() {
            // the game keeps the focus: the keys go to it
            if self.typist.is_none() {
                self.typist = self.content.emulator.typist();
            }
            if let Some(typist) = &self.typist {
                typist.type_keys(activation.taps);
            }
        }
        if activation.redraw {
            self.draw_osk();
        }
        if activation.close {
            self.outcome = Some(if activation.overlay {
                Outcome::Overlay
            } else {
                Outcome::Back
            });
        }
    }

    /// The pointer or a finger: a key is typed when released over the key it
    /// went down on; pressing anywhere else (or the right button) closes
    /// the keyboard.
    fn osk_pointer(&mut self, event: &PointerInput) {
        let Some((osk, piece)) = self.osk.as_mut() else {
            return;
        };
        let on_keyboard = piece.is(&event.surface);
        let key = if on_keyboard {
            osk.key_at(event.position.0 as f32, event.position.1 as f32)
        } else {
            None
        };
        match event.kind {
            PointerKind::Enter | PointerKind::Motion => {
                if osk.hover(key) {
                    self.draw_osk();
                }
            }
            PointerKind::Leave => {
                self.osk_press = None;
                if osk.hover(None) {
                    self.draw_osk();
                }
            }
            PointerKind::Press(BTN_LEFT) => {
                if let Some(key) = key {
                    osk.select(key);
                    self.draw_osk();
                }
                self.osk_press = Some(match key {
                    Some(key) => OskPress::Key(key),
                    None if on_keyboard => OskPress::Frame,
                    None => OskPress::Outside,
                });
            }
            PointerKind::Release(BTN_LEFT) => match self.osk_press.take() {
                Some(OskPress::Outside) => self.outcome = Some(Outcome::Back),
                Some(OskPress::Key(down)) if Some(down) == key => self.osk_activate(down),
                _ => {}
            },
            PointerKind::Press(BTN_RIGHT) => self.outcome = Some(Outcome::Back),
            _ => {}
        }
    }
}

/// The panel's margins (top, right, bottom, left): `margin` on its edge.
/// The edge of the screen the on-screen keyboard is at.
const fn osk_anchor(top: bool) -> Anchor {
    if top { Anchor::TOP } else { Anchor::BOTTOM }
}

/// The margin that pushes the keyboard `margin` pixels (negative) past its
/// edge, to slide it in and out.
const fn osk_margin(top: bool, margin: i32) -> [i32; 4] {
    if top {
        [margin, 0, 0, 0]
    } else {
        [0, 0, margin, 0]
    }
}

/// Where the dim goes: over the whole screen, taking the keyboard for the
/// task screen; a toast's card instead, in its place.
fn dim_spec(toast: Option<&toast_view::Shown>, side: Side, task: bool) -> Spec {
    toast.map_or(
        Spec {
            anchor: Anchor::all(),
            size: (0, 0),
            margin: [0; 4],
            keyboard: task,
            fade: true,
        },
        |card| toast_view::spec(card, side),
    )
}

/// An input event in the trace: when the compositor had it (`time`, its
/// milliseconds) and how long before it is handled (`lag`).
fn trace_input(name: &str, time: u32, (x, y): (impl Into<f64>, impl Into<f64>)) {
    if trace::enabled() {
        let (x, y): (f64, f64) = (x.into(), y.into());
        trace::event(
            name,
            format_args!(
                "time={time} lag={:.3} x={x:.1} y={y:.1}",
                trace::since(time)
            ),
        );
    }
}

/// A configure with the size a piece already shows: it is only committed
/// (which acknowledges the configure), not drawn again.
fn same_size(piece: &Piece, size: (u32, u32)) -> bool {
    let same = piece.size == size && piece.has_content();
    if same {
        piece.commit();
    }
    same
}

const fn edge_margin(side: Side, margin: i32) -> [i32; 4] {
    match side {
        Side::Right => [0, margin, 0, 0],
        Side::Left => [0, 0, 0, margin],
    }
}

/// What the overlay does whatever the display: sizes, keys, the pointer,
/// the focus.
impl State {
    /// A surface has its size (Wayland's configure; at once on X11).
    fn configured(&mut self, surface: &SurfaceId, size: (u32, u32)) {
        // The compositor configures a surface again whenever one of the
        // overlay's moves (the panel and the keyboard slide in, a frame at a
        // time), mostly with the size it had: what was drawn stays (the
        // commit takes the configure in).
        trace!("configure", "size={}x{}", size.0, size.1);
        if self.dim.is(surface) {
            let first = self.dim.size == (0, 0);
            if self.dim.size == size && self.dim.has_content() {
                self.dim.commit();
                return;
            }
            self.dim.size = size;
            self.draw_dim();
            if first && size.0 > 0 && size.1 > 0 {
                self.create_pieces();
                self.refresh_discs();
            }
        } else if let Some((_, piece)) = self.panel.as_mut().filter(|(_, piece)| piece.is(surface))
        {
            if same_size(piece, size) {
                return;
            }
            piece.size = size;
            self.draw_panel();
        } else if let Some((_, piece)) = self.clock.as_mut().filter(|(_, piece)| piece.is(surface))
        {
            if same_size(piece, size) {
                return;
            }
            piece.size = size;
            self.draw_clock();
        } else if let Some((_, piece)) = self.osk.as_mut().filter(|(_, piece)| piece.is(surface)) {
            if same_size(piece, size) {
                return;
            }
            piece.size = size;
            self.draw_osk();
        } else {
            self.manual_configured(surface, size);
        }
    }

    fn focus_in(&mut self) {
        log::debug!("keyboard focus");
        self.focused = true;
    }

    /// Another window took the keyboard (Alt+Tab, a click elsewhere): get
    /// out of the way.
    fn focus_out(&mut self) {
        if self.task_is_open() {
            // an installation goes on whoever has the keyboard
            self.focused = false;
            return;
        }
        if self.focused && self.outcome.is_none() {
            log::info!("keyboard focus lost: closing");
            self.outcome = Some(Outcome::Back);
        }
        self.focused = false;
    }

    fn key_press(&mut self, nav: Nav) {
        self.input(Input::press(nav));
    }

    /// Held keys repeat in the menu; the manual follows them being held.
    fn key_repeat(&mut self, nav: Nav) {
        match nav {
            Nav::Up | Nav::Down | Nav::Left | Nav::Right if !self.manual_is_open() => {
                self.navigate(nav);
            }
            // turning pages; a zoomed page follows the key being held instead
            Nav::Up | Nav::Down | Nav::Left | Nav::Right | Nav::PrevPage | Nav::NextPage
                if self.manual_is_open() =>
            {
                self.input(Input::press(nav));
            }
            // a held volume key goes on (the compositor repeats it, X11 sends presses)
            Nav::VolumeUp | Nav::VolumeDown => self.input(Input::press(nav)),
            _ => {}
        }
    }

    fn key_release(&mut self, nav: Nav) {
        self.input(Input::release(nav));
    }

    /// Hovering an entry highlights it, a click opens it; a click anywhere else
    /// (or the right button) closes the overlay; the wheel moves the selection.
    fn pointer(&mut self, event: &PointerInput) {
        if self.task.is_some() {
            self.task_pointer(event);
            return;
        }
        if self.osk.is_some() {
            self.osk_pointer(event);
            return;
        }
        if self.is_manual_surface(&event.surface) {
            self.manual_pointer(event);
            return;
        }
        let on_panel = self
            .panel
            .as_ref()
            .is_some_and(|(_, piece)| piece.is(&event.surface));
        let (x, y) = (event.position.0 as f32, event.position.1 as f32);
        let target = if on_panel {
            self.panel
                .as_ref()
                .and_then(|(panel, _)| panel.target_at(x, y))
        } else {
            None
        };
        match event.kind {
            PointerKind::Enter | PointerKind::Motion if self.press.is_some() => {
                self.drag(on_panel, (x, y));
            }
            PointerKind::Enter | PointerKind::Motion => self.hover(target),
            PointerKind::Leave => {
                self.press = None;
                self.stop_quit_hold();
                self.hover(None);
            }
            PointerKind::Press(BTN_LEFT) => {
                // Quit: held, it quits without saving; the release (a tap)
                // saves and quits
                if let Some((panel, _)) = self.panel.as_mut()
                    && let Some(target) = target
                    && panel.action(target) == Some(MenuAction::Quit { autosave: true })
                {
                    panel.select(target);
                    self.start_quit_hold();
                }
                // outside: closes on release, if it was not a drag
                self.press = Some(Press {
                    start: event.position,
                    target,
                    gesture: Gesture::Tap,
                });
            }
            PointerKind::Release(BTN_LEFT) => {
                if let Some(press) = self.press.take()
                    && press.gesture == Gesture::Tap
                {
                    self.tap(press, on_panel, x);
                }
            }
            PointerKind::Press(BTN_RIGHT) => self.navigate(Nav::Back),
            PointerKind::Wheel(steps) if on_panel && steps != 0 => {
                self.navigate(if steps < 0 { Nav::Up } else { Nav::Down });
            }
            _ => {}
        }
    }

    /// The button (or finger) held moved: a scroll, a slider following it,
    /// or nothing yet.
    fn drag(&mut self, on_panel: bool, (x, y): (f32, f32)) {
        let Some(mut press) = self.press else {
            return;
        };
        let Some((panel, _)) = self.panel.as_mut() else {
            return;
        };
        let (dx, dy) = (x - press.start.0 as f32, y - press.start.1 as f32);
        if press.gesture == Gesture::Tap && on_panel {
            let threshold = panel.row_height() * DRAG_THRESHOLD;
            if let Some(Target::Slider(index)) = press.target
                && dx.abs() >= threshold
                && dx.abs() > dy.abs()
            {
                press.gesture = Gesture::Slide(index);
            } else if dy.abs() >= threshold && panel.in_list(press.start.1 as f32) {
                press.gesture = Gesture::Scroll;
                press.start.1 = f64::from(y);
            }
        }
        match press.gesture {
            Gesture::Slide(index) => {
                let change = panel.slide_to(index, x, true);
                self.press = Some(press);
                self.slid(change);
                self.draw_menu_help();
                return;
            }
            Gesture::Scroll => {
                // pixel by pixel: dragging up shows what is below; a move
                // too small to scroll for yet is kept for the next (a finger
                // dragging slowly moves by less than a pixel at a time),
                // unless the list is at its end
                let moved = press.start.1 as f32 - y;
                let scrolled = panel.scroll_by(moved);
                trace!("scroll", "moved={moved:.2} scrolled={scrolled}");
                if scrolled {
                    press.start.1 = f64::from(y);
                    self.draw_panel();
                    self.draw_menu_help();
                } else if moved.abs() >= MIN_SCROLL {
                    press.start.1 = f64::from(y);
                }
            }
            Gesture::Tap => {}
        }
        self.press = Some(press);
    }

    /// A press released where it went down: what a click does.
    fn tap(&mut self, press: Press, on_panel: bool, x: f32) {
        if !on_panel {
            self.navigate(Nav::Back);
            return;
        }
        let Some(target) = press.target else {
            return;
        };
        let Some((panel, _)) = self.panel.as_mut() else {
            return;
        };
        if let Target::Slider(index) = target {
            // on the track: the value there; elsewhere: selected (and the
            // volume muted or unmuted)
            let change = panel.slide_to(index, x, false);
            if change.is_none() {
                panel.select(target);
                let volume =
                    panel.selected_action() == Some(MenuAction::Slider(SliderKind::Volume));
                self.draw_panel();
                if volume {
                    self.toggle_mute();
                }
            }
            self.slid(change);
            self.draw_menu_help();
        } else {
            self.choose(target);
        }
    }
}

/// X11's events.
impl State {
    /// The sizes of the windows created since, as configures.
    fn x11_configures(&mut self) {
        let configures = self
            .display
            .x11()
            .map(|x11| std::mem::take(&mut x11.configures))
            .unwrap_or_default();
        for (window, size) in configures {
            self.configured(&SurfaceId::X11(window), size);
        }
    }

    /// A volume key of the keyboard on X11, with the task screen open: the volume changes.
    fn x11_volume_key(&mut self, keycode: u8, pressed: bool) {
        if let Some(nav) = x11_key_nav(keycode).filter(|&nav| volume_key(nav).is_some()) {
            self.input(if pressed {
                Input::press(nav)
            } else {
                Input::release(nav)
            });
        }
    }

    fn x11_events(&mut self) {
        let Some(conn) = self.display.x11().map(|x11| Rc::clone(&x11.conn)) else {
            return;
        };
        loop {
            match conn.poll_for_event() {
                Ok(Some(event)) => self.x11_event(event),
                Ok(None) => break,
                Err(err) => {
                    log::error!("X11 connection lost: {err}");
                    self.outcome = Some(Outcome::Back);
                    break;
                }
            }
        }
    }

    fn x11_event(&mut self, event: XEvent) {
        let pointer = |window, x: i16, y: i16, kind| PointerInput {
            surface: SurfaceId::X11(window),
            position: (f64::from(x), f64::from(y)),
            kind,
        };
        match event {
            XEvent::Expose(event) if event.count == 0 => self.x11_expose(event.window),
            // (the task screen takes the keyboard: the volume keys, which it would not pass on to
            // the session's bindings, are handled here, and the key still goes to the terminal's
            // keyboard state)
            XEvent::KeyPress(event) if self.task.is_some() => {
                self.x11_volume_key(event.detail, true);
                self.x11_task_key(event.detail, event.state, true);
            }
            XEvent::KeyRelease(event) if self.task.is_some() => {
                self.x11_volume_key(event.detail, false);
                self.x11_task_key(event.detail, event.state, false);
            }
            XEvent::KeyPress(event) => {
                if let Some(nav) = x11_key_nav(event.detail) {
                    self.key_press(nav);
                }
            }
            XEvent::KeyRelease(event) => {
                if let Some(nav) = x11_key_nav(event.detail) {
                    self.key_release(nav);
                }
            }
            XEvent::ButtonPress(event) => {
                trace_input("pointer_press", event.time, (event.event_x, event.event_y));
                let kind = match event.detail {
                    1 => PointerKind::Press(BTN_LEFT),
                    3 => PointerKind::Press(BTN_RIGHT),
                    4 => PointerKind::Wheel(-1),
                    5 => PointerKind::Wheel(1),
                    _ => return,
                };
                self.pointer(&pointer(event.event, event.event_x, event.event_y, kind));
            }
            XEvent::ButtonRelease(event) => {
                trace_input(
                    "pointer_release",
                    event.time,
                    (event.event_x, event.event_y),
                );
                let kind = match event.detail {
                    1 => PointerKind::Release(BTN_LEFT),
                    3 => PointerKind::Release(BTN_RIGHT),
                    _ => return,
                };
                self.pointer(&pointer(event.event, event.event_x, event.event_y, kind));
            }
            XEvent::MotionNotify(event) => {
                trace_input("pointer_motion", event.time, (event.event_x, event.event_y));
                self.pointer(&pointer(
                    event.event,
                    event.event_x,
                    event.event_y,
                    PointerKind::Motion,
                ));
            }
            XEvent::EnterNotify(event) => self.pointer(&pointer(
                event.event,
                event.event_x,
                event.event_y,
                PointerKind::Enter,
            )),
            XEvent::LeaveNotify(event) => self.pointer(&pointer(
                event.event,
                event.event_x,
                event.event_y,
                PointerKind::Leave,
            )),
            XEvent::FocusIn(event) if event.mode != NotifyMode::GRAB => self.focus_in(),
            // a grab (a shortcut held by the window manager) or a child
            // window taking it is not another window taking the keyboard
            XEvent::FocusOut(event)
                if event.mode == NotifyMode::NORMAL && event.detail != NotifyDetail::INFERIOR =>
            {
                self.focus_out();
            }
            // the window manager restacking or mapping another window (a
            // fullscreen game raised again as it gets the focus back)
            XEvent::ConfigureNotify(event) => self.x11_restacked(event.window),
            XEvent::MapNotify(event) => self.x11_restacked(event.window),
            XEvent::Error(err) => log::warn!("X11 error: {err:?}"),
            _ => {}
        }
    }

    /// Another top-level window moved in the stack or showed up: put the
    /// overlay back on top of it.
    fn x11_restacked(&mut self, window: xproto::Window) {
        if let Some(x11) = self.display.x11()
            && !x11.is_top(window)
        {
            trace!("x11_raise", "window={window:#x}");
            log::debug!("window {window:#x} restacked: raising the overlay");
            x11.raise();
        }
    }

    /// Paint a window again: X11 keeps nothing of what is not on screen.
    fn x11_expose(&self, window: xproto::Window) {
        let pieces = [
            Some(&self.dim),
            self.panel.as_ref().map(|(_, piece)| piece),
            self.clock.as_ref().map(|(_, piece)| piece),
        ];
        if pieces
            .into_iter()
            .flatten()
            .any(|piece| piece.expose(window))
        {
            return;
        }
        if self
            .menu_help
            .as_ref()
            .is_some_and(|sub| sub.expose(window))
        {
            return;
        }
        self.manual_expose(window);
    }
}

/// The volume key a press is, if it is one.
const fn volume_key(nav: Nav) -> Option<volume::Key> {
    match nav {
        Nav::VolumeUp => Some(volume::Key::Up),
        Nav::VolumeDown => Some(volume::Key::Down),
        Nav::Mute => Some(volume::Key::Mute),
        _ => None,
    }
}

/// What a key does on X11, by its key code: an evdev code plus 8 with the
/// usual drivers (evdev, libinput), whatever the keyboard layout.
fn x11_key_nav(keycode: u8) -> Option<Nav> {
    use evdev::KeyCode;
    let code = KeyCode::new(u16::from(keycode).checked_sub(8)?);
    Some(match code {
        KeyCode::KEY_UP | KeyCode::KEY_KP8 => Nav::Up,
        KeyCode::KEY_DOWN | KeyCode::KEY_KP2 => Nav::Down,
        KeyCode::KEY_LEFT | KeyCode::KEY_KP4 => Nav::Left,
        KeyCode::KEY_RIGHT | KeyCode::KEY_KP6 => Nav::Right,
        KeyCode::KEY_PAGEUP | KeyCode::KEY_KP9 => Nav::PrevPage,
        KeyCode::KEY_PAGEDOWN | KeyCode::KEY_KP3 => Nav::NextPage,
        KeyCode::KEY_EQUAL | KeyCode::KEY_KPPLUS => Nav::ZoomIn,
        KeyCode::KEY_MINUS | KeyCode::KEY_KPMINUS => Nav::ZoomOut,
        KeyCode::KEY_ENTER | KeyCode::KEY_KPENTER | KeyCode::KEY_SPACE => Nav::Confirm,
        KeyCode::KEY_ESC | KeyCode::KEY_BACKSPACE => Nav::Back,
        KeyCode::KEY_F7 => Nav::Close,
        KeyCode::KEY_F2 => Nav::Audio,
        KeyCode::KEY_VOLUMEUP => Nav::VolumeUp,
        KeyCode::KEY_VOLUMEDOWN => Nav::VolumeDown,
        KeyCode::KEY_MUTE => Nav::Mute,
        _ => return None,
    })
}

impl LayerShellHandler for State {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.outcome = Some(Outcome::Back);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        self.configured(
            &SurfaceId::Wayland(layer.wl_surface().clone()),
            configure.new_size,
        );
    }
}

impl KeyboardHandler for State {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        self.focus_in();
    }

    /// The compositor gave the keyboard to another window (Alt+Tab, a
    /// click elsewhere): get out of the way.
    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
        self.focus_out();
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        log::debug!("key {:?}", event.keysym);
        if self.task.is_some() {
            // the volume keys work in the task screen too
            if let Some(nav) = key_nav(event.keysym).filter(|&nav| volume_key(nav).is_some()) {
                self.key_press(nav);
            }
            self.wayland_task_key(&event);
            return;
        }
        if let Some(nav) = key_nav(event.keysym) {
            self.key_press(nav);
        }
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if self.task.is_some() {
            if let Some(nav) = key_nav(event.keysym).filter(|&nav| volume_key(nav).is_some()) {
                self.key_repeat(nav);
            }
            self.wayland_task_key(&event);
            return;
        }
        if let Some(nav) = key_nav(event.keysym) {
            self.key_repeat(nav);
        }
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if let Some(nav) = key_nav(event.keysym) {
            self.key_release(nav);
        }
    }

    fn update_keymap(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        keymap: Keymap<'_>,
    ) {
        self.keymap = Layout::from_keymap_text(keymap.as_string());
        let layout = self.layout();
        if self
            .osk
            .as_mut()
            .is_some_and(|(osk, _)| osk.set_layout(layout))
        {
            self.draw_osk();
        }
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        if let Some(task) = self.task.as_mut() {
            task.set_modifiers(modifiers.ctrl, modifiers.shift);
        }
    }
}

/// What a key does: the arrows, Enter, Esc and F7 like a controller; Page
/// Up/Down turn the manual's pages, + and - zoom it.
fn key_nav(keysym: Keysym) -> Option<Nav> {
    Some(match keysym {
        Keysym::Up | Keysym::KP_Up => Nav::Up,
        Keysym::Down | Keysym::KP_Down => Nav::Down,
        Keysym::Left | Keysym::KP_Left => Nav::Left,
        Keysym::Right | Keysym::KP_Right => Nav::Right,
        Keysym::Prior | Keysym::KP_Prior => Nav::PrevPage,
        Keysym::Next | Keysym::KP_Next => Nav::NextPage,
        Keysym::plus | Keysym::equal | Keysym::KP_Add => Nav::ZoomIn,
        Keysym::minus | Keysym::KP_Subtract => Nav::ZoomOut,
        Keysym::Return | Keysym::KP_Enter | Keysym::space => Nav::Confirm,
        Keysym::Escape | Keysym::BackSpace => Nav::Back,
        Keysym::F7 => Nav::Close,
        Keysym::F2 => Nav::Audio,
        Keysym::XF86_AudioRaiseVolume => Nav::VolumeUp,
        Keysym::XF86_AudioLowerVolume => Nav::VolumeDown,
        Keysym::XF86_AudioMute => Nav::Mute,
        _ => return None,
    })
}

/// Linux's button codes (input-event-codes.h).
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

impl PointerHandler for State {
    fn pointer_frame(
        &mut self,
        conn: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            if trace::enabled() {
                let (name, time) = match event.kind {
                    PointerEventKind::Motion { time } => ("pointer_motion", time),
                    PointerEventKind::Press { time, .. } => ("pointer_press", time),
                    PointerEventKind::Release { time, .. } => ("pointer_release", time),
                    PointerEventKind::Axis { time, .. } => ("pointer_axis", time),
                    PointerEventKind::Enter { .. } | PointerEventKind::Leave { .. } => {
                        ("pointer_cross", 0)
                    }
                };
                trace_input(name, time, event.position);
            }
            let kind = match event.kind {
                PointerEventKind::Enter { .. } => {
                    if let Some(pointer) = &self.display.wl().pointer
                        && let Err(err) = pointer.set_cursor(conn, CursorIcon::Default)
                    {
                        log::debug!("cannot set the cursor: {err}");
                    }
                    PointerKind::Enter
                }
                PointerEventKind::Leave { .. } => PointerKind::Leave,
                PointerEventKind::Motion { .. } => PointerKind::Motion,
                PointerEventKind::Press { button, .. } => PointerKind::Press(button),
                PointerEventKind::Release { button, .. } => PointerKind::Release(button),
                PointerEventKind::Axis { vertical, .. } => {
                    PointerKind::Wheel(if vertical.discrete != 0 {
                        vertical.discrete
                    } else {
                        (vertical.absolute / 10.0) as i32
                    })
                }
            };
            self.pointer(&PointerInput {
                surface: SurfaceId::Wayland(event.surface.clone()),
                position: event.position,
                kind,
            });
        }
    }
}

impl State {
    /// Highlight what is under the pointer, without selecting it.
    fn hover(&mut self, target: Option<Target>) {
        let changed = self
            .panel
            .as_mut()
            .is_some_and(|(panel, _)| panel.hover(target));
        if changed {
            self.draw_panel();
        }
    }
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.display.wl().seat_state
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        log::debug!("seat capability: {capability}");
        let wl = self.display.wl();
        if capability == Capability::Keyboard && wl.keyboard.is_none() {
            match wl.seat_state.get_keyboard(qh, &seat, None) {
                Ok(keyboard) => wl.keyboard = Some(keyboard),
                Err(err) => log::warn!("no keyboard: {err}"),
            }
        }
        if capability == Capability::Touch && wl.touch.is_none() {
            match wl.seat_state.get_touch(qh, &seat) {
                Ok(touch) => wl.touch = Some(touch),
                Err(err) => log::warn!("no touch: {err}"),
            }
        }
        if capability == Capability::Pointer && wl.pointer.is_none() {
            let cursor_surface = wl.compositor.create_surface(qh);
            match wl.seat_state.get_pointer_with_theme::<Self, ()>(
                qh,
                &seat,
                wl.shm.wl_shm(),
                cursor_surface,
                ThemeSpec::default(),
            ) {
                Ok(pointer) => wl.pointer = Some(pointer),
                Err(err) => log::warn!("no pointer: {err}"),
            }
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard
            && let Some(keyboard) = self.display.wl().keyboard.take()
        {
            keyboard.release();
        }
        if capability == Capability::Touch
            && let Some(touch) = self.display.wl().touch.take()
        {
            touch.release();
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

/// A finger is a left button: a tap clicks, a drag scrolls or slides. One
/// finger at a time; the others are ignored.
impl TouchHandler for State {
    fn down(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: u32,
        time: u32,
        surface: wl_surface::WlSurface,
        id: i32,
        position: (f64, f64),
    ) {
        trace_input("touch_down", time, position);
        if self.finger.is_some() {
            return;
        }
        let surface = SurfaceId::Wayland(surface);
        self.finger = Some((id, surface.clone(), position));
        self.pointer(&PointerInput {
            surface,
            position,
            kind: PointerKind::Press(BTN_LEFT),
        });
    }

    fn up(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: u32,
        time: u32,
        id: i32,
    ) {
        trace_input("touch_up", time, (0.0, 0.0));
        let Some((finger, surface, position)) = self.finger.take() else {
            return;
        };
        if finger == id {
            self.pointer(&PointerInput {
                surface,
                position,
                kind: PointerKind::Release(BTN_LEFT),
            });
        } else {
            self.finger = Some((finger, surface, position));
        }
    }

    fn motion(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        time: u32,
        id: i32,
        position: (f64, f64),
    ) {
        trace_input("touch_motion", time, position);
        let Some((finger, surface, _)) = self.finger.clone() else {
            return;
        };
        if finger != id {
            return;
        }
        self.finger = Some((finger, surface.clone(), position));
        self.pointer(&PointerInput {
            surface,
            position,
            kind: PointerKind::Motion,
        });
    }

    fn shape(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: i32,
        _: f64,
        _: f64,
    ) {
    }

    fn orientation(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_touch::WlTouch,
        _: i32,
        _: f64,
    ) {
    }

    /// The compositor took the touch (a gesture of its own): nothing happens.
    fn cancel(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_touch::WlTouch) {
        self.finger = None;
        self.press = None;
    }
}

impl CompositorHandler for State {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }
    /// The compositor showed a surface's last buffer: what was put off
    /// meanwhile is drawn now.
    fn frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        time: u32,
    ) {
        let surface = SurfaceId::Wayland(surface.clone());
        let done = |piece: &str, waited: Option<f64>, late: bool| {
            trace!(
                "frame_done",
                "piece={piece} waited={:.3} time={time} ago={:.3} late={late}",
                waited.unwrap_or(-1.0),
                trace::since(time)
            );
        };
        if let Some((_, piece)) = self.panel.as_mut().filter(|(_, piece)| piece.is(&surface)) {
            done("panel", piece.frame_done(), self.late.panel);
            if self.late.panel {
                self.draw_panel();
            }
        } else if let Some((_, piece)) = self.osk.as_mut().filter(|(_, piece)| piece.is(&surface)) {
            done("osk", piece.frame_done(), self.late.osk);
            if self.late.osk {
                self.draw_osk();
            }
        } else if let Some((_, piece)) = self.clock.as_mut().filter(|(_, piece)| piece.is(&surface))
        {
            done("clock", piece.frame_done(), false);
        } else if self.dim.is(&surface) {
            done("dim", self.dim.frame_done(), self.late.task);
            if self.late.task {
                self.draw_task();
            }
        }
    }
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        output: &wl_output::WlOutput,
    ) {
        self.entered(output);
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.display.wl().output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.display.wl().shm
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.display.wl().registry_state
    }
    registry_handlers![OutputState, SeatState];
}

delegate_registry!(State);
wayland_client::delegate_noop!(State: WpAlphaModifierV1);
wayland_client::delegate_noop!(State: WpAlphaModifierSurfaceV1);
wayland_client::delegate_noop!(State: WpViewporter);
wayland_client::delegate_noop!(State: WpViewport);
wayland_client::delegate_noop!(
    State: wayland_protocols::wp::single_pixel_buffer::v1::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1
);
wayland_client::delegate_noop!(State: ignore wayland_client::protocol::wl_buffer::WlBuffer);
smithay_client_toolkit::delegate_dispatch2!(State);
