//! The side menu, which is like a page of retrostation's menus with
//! es-theme-imago: the sizes are `Metrics`', and the colours the theme's.
//!
//! At the top, over a darker band, the status line (the time, the network and
//! the battery), where retrostation has it on the screen, and the title. At
//! the bottom, over another band, the help. In between, the entries, flat from
//! side to side, the selected one in the accent colour; they scroll when they
//! do not all fit (smoothly when dragged). Under them, pinned (they do not
//! scroll, and hide while a page is open), the sliders (the brightness, the
//! volume), as tall as an entry: their icon and a thin track with a knob, like
//! the Switch's.
//! A page can take the entries' place: the save states' slots, or a list of
//! choices (the audio outputs and profiles, the System page).

use cosmic_text::Align;
use tiny_skia::{FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Transform};

use super::glyphs::Glyph;
use super::icons::Icon;
use super::metrics::Metrics;
use super::text::{FontRef, Fonts, TextBox};
use crate::emulator::EmuAction;
use crate::savestates::{SLOTS, StateMode};
use crate::system::SliderKind;
use crate::system::power::PowerAction;
use crate::system::status::Status;
use crate::theme::{MenuTheme, Rgba, TextStyle};

/// The least the list scrolls by (pixels): less is not worth a frame.
pub const MIN_SCROLL: f32 = 0.5;

/// The system menu's emblem (see `Panel::emblem`): how much of the title's
/// box it fills, and of the panel's width at most.
const EMBLEM_HEIGHT: f32 = 0.8;
const EMBLEM_WIDTH: f32 = 0.3;
/// The arrow in the round button of a page, relative to it, and where the
/// title is after it.
const BACK_ARROW: f32 = 0.62;
const AFTER_BACK: f32 = 1.35;
/// Opacity of that button: the text's colour, faint.
const BUTTON_ALPHA: u8 = 0x28;
/// Opacity of the highlight under the pointer: the accent, faint.
const HOVER_ALPHA: u8 = 0x1A;
/// Opacity of what an entry held down fills with: the colour of its text.
const HOLD_ALPHA: u8 = 0x50;
/// Opacity of the scrollbar.
const SCROLLBAR_ALPHA: u8 = 0xC0;

/// A help prompt: a button's glyph and what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpPrompt {
    pub glyph: Glyph,
    pub label: String,
}

/// What a menu entry does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Emulator(EmuAction),
    /// Open the save or load page.
    States(StateMode),
    /// Save into, or load, a slot.
    Slot(StateMode, u32),
    /// Choose a row of the open list page.
    Choice(usize),
    /// Quit the game; with `autosave` (the game loads the automatic state on
    /// start), tapped it saves that state first, and held down it quits
    /// without saving (see `QUIT_HOLD`).
    Quit {
        autosave: bool,
    },
    /// The System page (the update, the performance profiles).
    Power,
    /// A power option (in their popup: sleep, restart, turn off).
    PowerOption(PowerAction),
    /// A slider: Left/Right (or the mouse) change it.
    Slider(SliderKind),
}

/// One save state slot on its page.
pub struct SlotView {
    pub number: u32,
    pub label: String,
    /// When it was saved, or that it is empty.
    pub detail: String,
    pub preview: Option<Pixmap>,
    /// Empty slots cannot be loaded.
    pub enabled: bool,
}

/// The save (or load) page: the slots, shown instead of the main entries.
pub struct SlotPage {
    pub mode: StateMode,
    pub title: String,
    pub slots: Vec<SlotView>,
}

/// What a row of a list page is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// A title for the rows under it; it cannot be chosen.
    Header,
    /// Something to choose, marked when it is the current one.
    Choice { checked: bool, enabled: bool },
}

/// One row of a list page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRow {
    pub label: String,
    pub kind: RowKind,
    /// Its icon (a choice's), where a checked one would have its tick.
    pub icon: Option<Icon>,
}

/// A page of choices, shown instead of the main entries (the audio outputs
/// and profiles, the power options).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListPage {
    pub title: String,
    pub rows: Vec<ListRow>,
}

/// The page shown instead of the main entries.
enum Page {
    Slots(SlotPage),
    List(ListPage),
}

impl Page {
    fn title(&self) -> &str {
        match self {
            Self::Slots(page) => &page.title,
            Self::List(page) => &page.title,
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Slots(page) => page.slots.len(),
            Self::List(page) => page.rows.len(),
        }
    }
}

/// The height of the capitals, relative to the font's size, and the space of
/// a line.
const LETTER_HEIGHT: f32 = 0.72;
const LINE_SPACING: f32 = 1.5;
/// An entry's icon and the space after it, relative to its capitals.
const ROW_ICON: f32 = 1.7;
const ROW_ICON_GAP: f32 = 0.85;
/// The help's glyphs, relative to its capitals.
const HELP_GLYPH: f32 = 1.5;
/// A slot's margin above and below its preview, part of its row's height.
const PREVIEW_MARGIN: f32 = 0.1;
/// How far from its frame's size an image may be and still be drawn as it
/// is (rounding its sides to whole pixels makes it up to one off).
const FITTED: f32 = 0.02;
/// How small a text may get to fit where it goes, before it is cut.
const MIN_FIT: f32 = 0.7;
/// Opacity of the frame drawn where a slot has no preview.
const EMPTY_PREVIEW_ALPHA: u8 = 0x30;
/// Opacity of the text of a slot that cannot be chosen.
pub(super) const DISABLED_ALPHA: u8 = 0x80;

#[derive(Debug, Clone)]
pub struct MenuItem {
    pub label: String,
    pub action: MenuAction,
    /// Entries that can do nothing right now are shown dimmed.
    pub enabled: bool,
    /// A slider's value, 0 to 1.
    pub value: Option<f32>,
    /// The volume's slider: muted (its value kept).
    pub muted: bool,
}

impl MenuItem {
    pub const fn new(label: String, action: MenuAction) -> Self {
        Self {
            label,
            action,
            enabled: true,
            value: None,
            muted: false,
        }
    }
}

/// The status line above the header.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatusBar {
    /// The time played, on the left.
    pub play_time: Option<String>,
    /// The time.
    pub time: Option<String>,
    /// The AM/PM marker, drawn smaller after the time.
    pub meridiem: Option<String>,
    pub status: Status,
    /// Whether the battery's percentage shows next to its icon.
    pub battery_percent: bool,
}

impl StatusBar {
    fn is_empty(&self) -> bool {
        self.play_time.is_none()
            && self.time.is_none()
            && self.status.network.is_none()
            && self.status.battery.is_none()
    }
}

/// The status line's font, relative to its unit; its icons, relative to the
/// font, and the space between them, relative to the icons.
const STATUS_FONT: f32 = 0.0183 * 1.25;
const STATUS_ICON: f32 = 0.7 * 1.35;
const STATUS_GAP: f32 = 0.6;
/// The space at its sides, relative to its unit, and above it, relative to
/// that.
const STATUS_MARGIN: f32 = 0.0171 * 0.67;
const STATUS_TOP: f32 = 0.25;
/// The AM/PM marker, next to the time.
const MERIDIEM_SCALE: f32 = 0.7;
/// Half the height of the digits, relative to the font's size.
const HALF_DIGIT: f32 = 0.355;

/// How the status line is drawn, and where: retrostation's `StatusBar`.
#[derive(Debug, Clone)]
struct StatusLine {
    font: FontRef,
    icon_size: f32,
    margin: f32,
    top: f32,
    color: Rgba,
}

impl StatusLine {
    fn new(style: &TextStyle, unit: f32) -> Self {
        let size = (STATUS_FONT * unit).round();
        let margin = (STATUS_MARGIN * unit).round();
        Self {
            font: font(style, size).bold(),
            icon_size: (STATUS_FONT * unit * STATUS_ICON).round().max(1.0),
            margin,
            top: (margin * STATUS_TOP).round(),
            color: style.color,
        }
    }

    /// Where it ends.
    fn bottom(&self) -> f32 {
        self.top + self.font.line_height
    }

    /// The middle of its row.
    fn middle(&self) -> f32 {
        self.top + self.font.line_height / 2.0
    }

    /// Where the top of its icons is.
    fn icon_top(&self) -> f32 {
        (self.middle() - self.icon_size / 2.0).round()
    }

    /// Draw a text that ends at `right`, as wide as `room` (the widest text
    /// there can be, for the rest not to move): where it starts.
    fn text(
        &self,
        pixmap: &mut Pixmap,
        fonts: &mut Fonts,
        font: &FontRef,
        (text, room): (&str, &str),
        (right, middle): (f32, f32),
    ) -> f32 {
        let width = fonts.measure(font, room).ceil() + 1.0;
        fonts.draw(
            pixmap,
            font,
            text,
            TextBox {
                x: right - width,
                y: middle - font.line_height / 2.0,
                width,
                height: font.line_height,
                align: Align::Right,
            },
            self.color,
        );
        right - width
    }

    /// Draw the battery, the network and the time, right to left from the
    /// right edge of a panel this wide: where they end (their left).
    fn draw(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, bar: &StatusBar, width: f32) -> f32 {
        let gap = self.icon_size * STATUS_GAP;
        let middle = self.middle();
        let mut right = width - self.margin;
        if let Some(battery) = bar.status.battery {
            if bar.battery_percent {
                let percent = format!("{}%", battery.percent);
                let at = (right, middle);
                right = self.text(pixmap, fonts, &self.font, (&percent, &percent), at) - gap;
            }
            if let Some(image) = super::battery::render(
                battery.percent,
                battery.charging,
                self.icon_size,
                self.color.to_color(),
            ) {
                right -= image.width() as f32;
                let at = (right.round() as i32, self.icon_top() as i32);
                crate::ui::blit(pixmap, &image, at);
            }
            right -= gap;
        }
        if let Some(network) = bar.status.network {
            right -= self.icon_size;
            draw_icon(
                pixmap,
                Icon::network(network),
                self.icon_size,
                (right, self.icon_top()),
                self.color,
            );
            right -= gap;
        }
        if let Some(time) = &bar.time {
            if let Some(meridiem) = &bar.meridiem {
                // smaller, on the time's baseline
                let small = FontRef {
                    size: (self.font.size * MERIDIEM_SCALE).round(),
                    line_height: self.font.line_height * MERIDIEM_SCALE,
                    ..self.font.clone()
                };
                let lower = middle + HALF_DIGIT * (self.font.size - small.size);
                let at = (right, lower);
                right = self.text(pixmap, fonts, &small, (meridiem, meridiem), at) - gap;
            }
            let widest: String = time
                .chars()
                .map(|c| if c.is_ascii_digit() { '0' } else { c })
                .collect();
            right = self.text(pixmap, fonts, &self.font, (time, &widest), (right, middle));
        }
        right
    }
}

/// A slider's track and knob, relative to its row's height.
const TRACK_THICKNESS: f32 = 0.1;
const KNOB_RADIUS: f32 = 0.18;
/// Opacity of the part of a slider's track past its value.
pub(super) const TRACK_ALPHA: u8 = 0x50;

/// What can be highlighted: an entry of the scrolling list (a slot on a
/// save state page) or a slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Item(usize),
    Slider(usize),
}

/// A style's font at a size.
fn font(style: &TextStyle, size: f32) -> FontRef {
    FontRef {
        path: style.font.clone(),
        size,
        line_height: size * LINE_SPACING,
        bold: false,
    }
}

/// A kind of text of the theme at its size.
#[derive(Debug, Clone)]
pub(super) struct Element {
    pub font: FontRef,
    pub letter_height: f32,
    pub color: Rgba,
}

impl Element {
    pub(super) fn new(style: &TextStyle, size: f32) -> Self {
        Self {
            font: font(style, size),
            letter_height: size * LETTER_HEIGHT,
            color: style.color,
        }
    }
}

/// An entry as it is drawn.
struct Entry<'a> {
    label: &'a str,
    icon: Option<Icon>,
    /// Whether its text leaves room for an icon.
    icon_room: bool,
    /// Whether it opens a page: an arrow at its end.
    arrow: bool,
    enabled: bool,
}

pub struct Panel {
    pub width: u32,
    theme: MenuTheme,
    metrics: Metrics,
    title: String,
    /// The scrolling entries.
    items: Vec<MenuItem>,
    /// The sliders, pinned at the bottom (brightness first).
    sliders: Vec<MenuItem>,
    selected: Target,
    /// What is under the mouse pointer: highlighted, not selected.
    hovered: Option<Target>,
    /// The page shown instead of the entries, when open; its slots or rows
    /// are `Target::Item`s.
    page: Option<Page>,
    /// What was selected, and the scroll, when the page was opened.
    main_selected: Target,
    main_scroll: f32,
    /// How far the entries (or the slots) are scrolled, in pixels.
    scroll: f32,
    /// The entry last selected, to go back to it.
    item_memory: usize,
    /// How far the selected entry has been held down (0 to 1), for the
    /// ones that do something else when held: it fills.
    hold: Option<f32>,
    /// The status line above the header.
    status_bar: StatusBar,
    /// Whether the main entries show their icons.
    icons: bool,
    /// The help prompts, at the bottom (the first ones fit first).
    help: Vec<HelpPrompt>,
    /// What the header shows on the main page when there is no title (the
    /// system's menu): a controller, the Switch, or nothing.
    emblem: Option<Icon>,
    /// A popup in the middle of the screen (the power options): only the
    /// header and the entries, as tall as they are.
    popup: bool,
    /// A line about the game's state under the header (the disc in the
    /// drive), on the main page.
    status: Option<String>,
    status_line: StatusLine,
    title_element: Element,
    text: Element,
    group: Element,
    small: Element,
    help_element: Element,
}

impl Panel {
    pub fn new(
        theme: &MenuTheme,
        screen: (u32, u32),
        fonts: &mut Fonts,
        title: &str,
        items: Vec<MenuItem>,
    ) -> Self {
        let metrics = theme.metrics(screen);
        let text = Element::new(&theme.text, metrics.text());
        let mut panel = Self {
            width: metrics.menu_width(fonts.measure(&text.font, "S")) as u32,
            title: title.to_owned(),
            items,
            sliders: Vec::new(),
            selected: Target::Item(0),
            hovered: None,
            page: None,
            main_selected: Target::Item(0),
            main_scroll: 0.0,
            scroll: 0.0,
            item_memory: 0,
            hold: None,
            status_bar: StatusBar::default(),
            icons: true,
            help: Vec::new(),
            emblem: None,
            popup: false,
            status: None,
            status_line: StatusLine::new(&theme.status, metrics.unit),
            title_element: Element::new(&theme.text, metrics.title()),
            text,
            group: Element::new(&theme.group, metrics.group()),
            small: Element::new(&theme.text_small, metrics.small()),
            help_element: Element::new(&theme.help, metrics.help()),
            theme: theme.clone(),
            metrics,
        };
        panel.fix_selection();
        panel
    }

    /// What the quit entry does (with or without saving first), if there
    /// is one: X on it does it at once.
    pub fn quit_action(&self) -> Option<MenuAction> {
        self.items
            .iter()
            .filter(|item| item.enabled)
            .map(|item| item.action)
            .find(|action| matches!(action, MenuAction::Quit { .. }))
    }

    /// How far the selected entry has been held down (None: it is not);
    /// true when it changed.
    pub fn set_hold(&mut self, hold: Option<f32>) -> bool {
        let hold = hold.map(|progress| progress.clamp(0.0, 1.0));
        let changed = hold != self.hold;
        self.hold = hold;
        changed
    }

    /// The line under the header (None: none).
    pub fn set_status(&mut self, status: Option<String>) {
        self.status = status;
        self.scroll_to_selection();
    }

    /// The status line above the header; true when it changed.
    pub fn set_status_bar(&mut self, bar: StatusBar) -> bool {
        let changed = bar != self.status_bar;
        self.status_bar = bar;
        changed
    }

    /// Set a slider, adding it (brightness first) when the menu does not
    /// have it yet.
    pub fn set_slider(&mut self, kind: SliderKind, label: &str, value: f32, muted: bool) {
        let action = MenuAction::Slider(kind);
        if let Some(item) = self.sliders.iter_mut().find(|item| item.action == action) {
            item.value = Some(value.clamp(0.0, 1.0));
            item.muted = muted;
            return;
        }
        let position = self
            .sliders
            .iter()
            .position(|item| {
                matches!(item.action, MenuAction::Slider(other) if slider_order(other) > slider_order(kind))
            })
            .unwrap_or(self.sliders.len());
        let mut item = MenuItem::new(label.to_owned(), action);
        item.value = Some(value.clamp(0.0, 1.0));
        item.muted = muted;
        self.sliders.insert(position, item);
        // the same slider stays selected
        for selected in [&mut self.selected, &mut self.main_selected] {
            if let Target::Slider(index) = selected
                && position <= *index
            {
                *index += 1;
            }
        }
        self.fix_selection();
        self.scroll_to_selection();
    }

    /// Move the selected slider by `delta`: what changed, if it is a slider.
    pub fn adjust(&mut self, delta: f32) -> Option<(SliderKind, f32)> {
        self.set_selected_value(|value| value + delta)
    }

    /// Set a slider from the pointer at `x` (surface coordinates): what
    /// changed, if `x` is on its track (or `force`, while dragging).
    pub fn slide_to(&mut self, index: usize, x: f32, force: bool) -> Option<(SliderKind, f32)> {
        let (start, end) = self.track();
        // a fingertip's width around the track
        let slack = self.row_height() * 0.3;
        if !force && (x < start - slack || x > end + slack) {
            return None;
        }
        if self.page.is_some() || index >= self.sliders.len() {
            return None;
        }
        self.selected = Target::Slider(index);
        let value = (x - start) / (end - start);
        self.set_selected_value(|_| value)
    }

    /// Move the volume slider by `delta` wherever the selection is: what
    /// changed, if the volume is there and no page is open.
    pub fn adjust_volume(&mut self, delta: f32) -> Option<(SliderKind, f32)> {
        if self.page.is_some() {
            return None;
        }
        let index = self
            .sliders
            .iter()
            .position(|item| item.action == MenuAction::Slider(SliderKind::Volume))?;
        self.set_slider_value(index, |value| value + delta)
    }

    fn set_selected_value(&mut self, change: impl Fn(f32) -> f32) -> Option<(SliderKind, f32)> {
        let (None, Target::Slider(index)) = (&self.page, self.selected) else {
            return None;
        };
        self.set_slider_value(index, change)
    }

    fn set_slider_value(
        &mut self,
        index: usize,
        change: impl Fn(f32) -> f32,
    ) -> Option<(SliderKind, f32)> {
        let item = self.sliders.get_mut(index)?;
        let (MenuAction::Slider(kind), Some(value), true) = (item.action, item.value, item.enabled)
        else {
            return None;
        };
        // whole percents, as shown
        let new = (change(value).clamp(0.0, 1.0) * 100.0).round() / 100.0;
        if (new - value).abs() < f32::EPSILON {
            return None;
        }
        item.value = Some(new);
        // moving the volume unmutes it (the mixer does too)
        if new > 0.0 {
            item.muted = false;
        }
        Some((kind, new))
    }

    /// Mute or unmute the volume, when its slider is selected: whether it
    /// is muted now.
    pub fn toggle_mute(&mut self) -> Option<bool> {
        let (None, Target::Slider(index)) = (&self.page, self.selected) else {
            return None;
        };
        let item = self
            .sliders
            .get_mut(index)
            .filter(|item| item.action == MenuAction::Slider(SliderKind::Volume) && item.enabled)?;
        item.muted = !item.muted;
        Some(item.muted)
    }

    /// What is selected.
    pub const fn selected(&self) -> Target {
        self.selected
    }

    /// Select something of the current page (from the pointer).
    pub fn select(&mut self, target: Target) {
        if self.exists(target) {
            self.set_selected(target);
        }
    }

    fn set_selected(&mut self, target: Target) {
        self.selected = target;
        match target {
            Target::Item(index) if self.page.is_none() => self.item_memory = index,
            _ => {}
        }
        self.scroll_to_selection();
    }

    /// Whether a target is there on the current page.
    fn exists(&self, target: Target) -> bool {
        match (target, &self.page) {
            (Target::Item(index), _) => self.selectable(index),
            (_, Some(_)) => false,
            (Target::Slider(index), None) => index < self.sliders.len(),
        }
    }

    /// Whether an entry (a slot, a row) of the current page can be selected:
    /// it is there, and is not a header.
    fn selectable(&self, index: usize) -> bool {
        match &self.page {
            Some(Page::List(page)) => page
                .rows
                .get(index)
                .is_some_and(|row| row.kind != RowKind::Header),
            _ => index < self.count(),
        }
    }

    /// Something that exists selected (the first stop when what was
    /// selected is gone, or was never there).
    fn fix_selection(&mut self) {
        if !self.exists(self.selected)
            && let Some(first) = self.stops().first().copied()
        {
            self.set_selected(first);
        }
    }

    /// Where Up and Down stop, in order: the entries and the sliders.
    fn stops(&self) -> Vec<Target> {
        let mut stops: Vec<Target> = (0..self.count())
            .filter(|&index| self.selectable(index))
            .map(Target::Item)
            .collect();
        if self.page.is_none() {
            stops.extend((0..self.sliders.len()).map(Target::Slider));
        }
        stops
    }

    /// Up or Down: the previous or next stop, round; true when it changed.
    pub fn move_selection(&mut self, delta: i32) -> bool {
        let stops = self.stops();
        if stops.is_empty() {
            return false;
        }
        let current = stops
            .iter()
            .position(|stop| *stop == self.selected)
            .unwrap_or(0);
        let next = stops[(current as i32 + delta).rem_euclid(stops.len() as i32) as usize];
        let changed = next != self.selected;
        self.set_selected(next);
        changed
    }

    /// To the sliders from the entries, and back; true when it changed.
    pub fn toggle_footer(&mut self) -> bool {
        if matches!(self.selected, Target::Item(_)) {
            self.go_to_footer()
        } else {
            self.go_to_list()
        }
    }

    /// To the first slider; true when it changed.
    pub fn go_to_footer(&mut self) -> bool {
        self.go(Target::Slider(0))
    }

    /// Back to the entry last selected; true when it changed.
    pub fn go_to_list(&mut self) -> bool {
        self.go(Target::Item(
            self.item_memory.min(self.count().saturating_sub(1)),
        ))
    }

    fn go(&mut self, target: Target) -> bool {
        if self.page.is_some() || target == self.selected || !self.exists(target) {
            return false;
        }
        self.set_selected(target);
        true
    }

    /// The entries' icon size.
    fn row_icon(&self) -> f32 {
        (self.text.letter_height * ROW_ICON).round().max(1.0)
    }

    /// The space between an entry's icon and its text.
    fn icon_gap(&self) -> f32 {
        (self.text.letter_height * ROW_ICON_GAP).round()
    }

    /// The horizontal span of the sliders' tracks: from after the icon to the
    /// end of the row's padding.
    fn track(&self) -> (f32, f32) {
        let padding = self.metrics.row_padding();
        let start = padding + self.row_icon() + self.icon_gap();
        (start, self.width as f32 - padding)
    }

    /// Change the label of an entry and whether it can be chosen.
    pub fn set_entry(&mut self, action: MenuAction, label: Option<&str>, enabled: bool) {
        for item in self.items.iter_mut().filter(|item| item.action == action) {
            if let Some(label) = label {
                label.clone_into(&mut item.label);
            }
            item.enabled = enabled;
        }
    }

    /// The help prompts at the bottom of the panel (none: no strip); true when they changed.
    pub fn set_help(&mut self, prompts: Vec<HelpPrompt>) -> bool {
        let changed = self.help != prompts;
        self.help = prompts;
        if changed {
            self.scroll_to_selection();
        }
        changed
    }

    /// Show or hide the icons of the main entries.
    pub fn set_icons(&mut self, icons: bool) {
        self.icons = icons;
    }

    /// What the header shows instead of a title (see `emblem`).
    pub fn set_emblem(&mut self, emblem: Option<Icon>) {
        self.emblem = emblem;
    }

    /// Show a save state page instead of the main entries.
    pub fn open_page(&mut self, mut page: SlotPage) {
        // scaled once, not at every frame (one of a game's own size takes
        // more than the rest of the page to draw)
        let (width, height) = self.preview_size();
        for slot in &mut page.slots {
            if let Some(preview) = &slot.preview {
                slot.preview = scaled_to_fit(preview, width, height).or(slot.preview.take());
            }
        }
        let first = page.slots.iter().position(|slot| slot.enabled).unwrap_or(0);
        self.show_page(Page::Slots(page), first);
    }

    /// Show a page of choices instead of the main entries, the first choice
    /// selected.
    pub fn open_list(&mut self, page: ListPage) {
        let first = first_choice(&page);
        self.show_page(Page::List(page), first);
    }

    fn show_page(&mut self, page: Page, first: usize) {
        self.main_selected = self.selected;
        self.main_scroll = self.scroll;
        self.hovered = None;
        self.page = Some(page);
        self.scroll = 0.0;
        self.set_selected(Target::Item(first));
    }

    /// Change the rows of the open page of choices (what they say changed):
    /// row `select` is selected, or the one that was (the same place) when
    /// there is none; the first choice when that one cannot be. False when no
    /// page of choices is open.
    pub fn update_list(&mut self, page: ListPage, select: Option<usize>) -> bool {
        let Some(Page::List(shown)) = &mut self.page else {
            return false;
        };
        *shown = page;
        let wanted = select.unwrap_or(match self.selected {
            Target::Item(index) => index,
            Target::Slider(_) => 0,
        });
        self.hovered = None;
        let target = if self.selectable(wanted) {
            wanted
        } else if let Some(Page::List(page)) = &self.page {
            first_choice(page)
        } else {
            0
        };
        self.set_selected(Target::Item(target));
        true
    }

    /// The row selected on the open list page.
    pub fn selected_row(&self) -> Option<usize> {
        match (&self.page, self.selected) {
            (Some(Page::List(_)), Target::Item(index)) => Some(index),
            _ => None,
        }
    }

    /// Whether a page is shown.
    pub const fn page_open(&self) -> bool {
        self.page.is_some()
    }

    /// Back to the main entries; false when no page was open.
    pub fn close_page(&mut self) -> bool {
        if self.page.take().is_none() {
            return false;
        }
        self.selected = self.main_selected;
        self.scroll = self.main_scroll;
        self.hovered = None;
        self.fix_selection();
        self.scroll_to_selection();
        true
    }

    /// How many entries (or slots) the current page has.
    fn count(&self) -> usize {
        self.page.as_ref().map_or(self.items.len(), Page::len)
    }

    /// Make it a popup (see `popup`): set before showing it.
    pub fn set_popup(&mut self) {
        self.popup = true;
        self.scroll_to_selection();
    }

    /// A popup's height: its header and all its entries (no more than the
    /// screen's).
    pub fn popup_height(&self) -> u32 {
        let height = self.header_height() + self.content_height() + self.help_height();
        height.min(self.metrics.height).ceil() as u32
    }

    /// The height of a main entry (and of a slider).
    pub fn row_height(&self) -> f32 {
        self.metrics.row_height()
    }

    /// Whether the sliders show: not on a page.
    fn footer_shown(&self) -> bool {
        self.page.is_none() && !self.sliders.is_empty()
    }

    /// The height of the help's band.
    fn help_height(&self) -> f32 {
        self.metrics.height - self.metrics.page_bottom()
    }

    /// The height of what is pinned at the bottom: the sliders, then the
    /// help.
    fn footer_height(&self) -> f32 {
        let sliders = if self.footer_shown() {
            self.sliders.len() as f32 * self.row_height()
        } else {
            0.0
        };
        sliders + self.help_height()
    }

    /// Where the scrolling entries are: from under the header to the
    /// footer.
    fn list_area(&self) -> (f32, f32) {
        let top = self.header_height();
        let end = if self.popup {
            self.popup_height() as f32
        } else {
            self.metrics.height
        };
        let bottom = (end - self.footer_height()).max(top + 1.0);
        (top, bottom)
    }

    /// The height of a row of the current page.
    fn pitch(&self) -> f32 {
        match self.page {
            Some(Page::Slots(_)) => self.slot_height(),
            _ => self.row_height(),
        }
    }

    /// The height of all the current page's entries.
    fn content_height(&self) -> f32 {
        self.count() as f32 * self.pitch()
    }

    /// How far the current page can scroll.
    fn max_scroll(&self) -> f32 {
        let (top, bottom) = self.list_area();
        (self.content_height() - (bottom - top)).max(0.0)
    }

    /// Scroll so that the selected entry shows whole.
    fn scroll_to_selection(&mut self) {
        if let Target::Item(index) = self.selected {
            let (top, bottom) = self.list_area();
            let pitch = self.pitch();
            let row_top = index as f32 * pitch;
            if row_top < self.scroll {
                self.scroll = row_top;
            } else if row_top + pitch > self.scroll + (bottom - top) {
                self.scroll = row_top + pitch - (bottom - top);
            }
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    /// Whether `y` (surface coordinates) is on the scrolling entries.
    pub fn in_list(&self, y: f32) -> bool {
        let (top, bottom) = self.list_area();
        (top..bottom).contains(&y)
    }

    /// Scroll the current page by `pixels` (down when positive), keeping a
    /// selected entry among the ones shown whole; true when it moved.
    pub fn scroll_by(&mut self, pixels: f32) -> bool {
        let scroll = (self.scroll + pixels).clamp(0.0, self.max_scroll());
        if (scroll - self.scroll).abs() < MIN_SCROLL {
            return false;
        }
        self.scroll = scroll;
        if let Target::Item(index) = self.selected {
            let (top, bottom) = self.list_area();
            let pitch = self.pitch();
            // the rows shown whole (a hair of slack for rounding)
            let first = ((scroll - 0.5) / pitch).ceil().max(0.0) as usize;
            let last = (((scroll + bottom - top + 0.5) / pitch).floor() as usize).saturating_sub(1);
            let last = last.max(first).min(self.count().saturating_sub(1));
            let clamped = index.clamp(first.min(last), last);
            if clamped != index {
                self.selected = Target::Item(clamped);
                if self.page.is_none() {
                    self.item_memory = clamped;
                }
            }
        }
        true
    }

    /// Highlight what is under the pointer (None: nothing); true when it
    /// changed.
    pub fn hover(&mut self, target: Option<Target>) -> bool {
        let target = target.filter(|target| self.exists(*target));
        let changed = target != self.hovered;
        self.hovered = target;
        changed
    }

    /// What a target does (None: nothing, e.g. an empty slot to load).
    pub fn action(&self, target: Target) -> Option<MenuAction> {
        let entry = |items: &[MenuItem], index: usize| {
            items
                .get(index)
                .filter(|item| item.enabled)
                .map(|item| item.action)
        };
        match (&self.page, target) {
            (Some(Page::Slots(page)), Target::Item(index)) => page
                .slots
                .get(index)
                .filter(|slot| slot.enabled)
                .map(|slot| MenuAction::Slot(page.mode, slot.number)),
            (Some(Page::List(page)), Target::Item(index)) => page
                .rows
                .get(index)
                .filter(|row| matches!(row.kind, RowKind::Choice { enabled: true, .. }))
                .map(|_| MenuAction::Choice(index)),
            (Some(_), _) => None,
            (None, Target::Item(index)) => entry(&self.items, index),
            (None, Target::Slider(index)) => entry(&self.sliders, index),
        }
    }

    pub fn selected_action(&self) -> Option<MenuAction> {
        self.action(self.selected)
    }

    /// What is at a point of the panel (surface coordinates), if anything.
    pub fn target_at(&self, _x: f32, y: f32) -> Option<Target> {
        let (top, bottom) = self.list_area();
        if y < top {
            return None;
        }
        if y < bottom {
            let index = ((y - top + self.scroll) / self.pitch()) as usize;
            return self.selectable(index).then_some(Target::Item(index));
        }
        if !self.footer_shown() {
            return None;
        }
        let index = ((y - bottom) / self.row_height()) as usize;
        (index < self.sliders.len()).then_some(Target::Slider(index))
    }

    /// The height of a slot row: the visible ones fill the list, with
    /// previews no larger than about a third of the panel's width.
    fn slot_height(&self) -> f32 {
        let (top, bottom) = self.list_area();
        let visible = ((bottom - top) / (self.width as f32 * 0.3)).floor() as usize;
        (bottom - top) / visible.clamp(1, SLOTS.len()) as f32
    }

    /// A slot's preview frame (width, height): 4:3, as tall as its row but
    /// for a margin above and below.
    fn preview_size(&self) -> (f32, f32) {
        let height = self.slot_height() * (1.0 - 2.0 * PREVIEW_MARGIN);
        (height * 4.0 / 3.0, height)
    }

    /// The header's title: the page's, else the game's.
    fn header_title(&self) -> &str {
        self.page.as_ref().map_or(self.title.as_str(), Page::title)
    }

    /// Whether the header has a title row: a title, or the emblem in its
    /// place on the main page.
    fn has_title(&self) -> bool {
        !self.header_title().is_empty() || (self.page.is_none() && self.emblem.is_some())
    }

    /// The status line, shown on the main page only.
    fn status_line(&self) -> Option<&str> {
        self.page
            .is_none()
            .then_some(self.status.as_deref())
            .flatten()
    }

    /// Where the title's row starts: under the status line, or close to the
    /// edge of a popup.
    fn title_top(&self) -> f32 {
        if self.popup {
            self.metrics.title_gap()
        } else {
            self.metrics.title_top()
        }
    }

    /// The header's band: the status line, the title and the disc line.
    fn header_height(&self) -> f32 {
        let height = if self.popup {
            self.metrics.title_height() + 2.0 * self.metrics.title_gap()
        } else if self.has_title() {
            self.metrics.page_top()
        } else if self.status_bar.is_empty() {
            0.0
        } else {
            self.status_line.bottom() + self.metrics.title_gap()
        };
        let line = self.small.font.line_height;
        (height + self.status_line().map_or(0.0, |_| line)).round()
    }

    /// Draw the whole panel for a surface of this height, on the `last`
    /// frame's pixmap when that has the size: none to allocate and clear at
    /// every frame (all of it is painted over).
    pub fn render(&self, fonts: &mut Fonts, height: u32, last: Option<Pixmap>) -> Option<Pixmap> {
        let height = height.max(1);
        let mut pixmap = match last {
            Some(last) if last.width() == self.width && last.height() == height => last,
            _ => Pixmap::new(self.width, height)?,
        };
        let width = self.width as f32;
        pixmap.fill(self.theme.background.to_color());

        let padding = self.metrics.row_padding();
        let header = self.header_height();
        // the entries first: the header and the footer cover what scrolled
        // past them
        self.draw_line(&mut pixmap, header, self.theme.edge_line);
        match &self.page {
            Some(Page::Slots(page)) => self.draw_slots(&mut pixmap, fonts, page, padding),
            Some(Page::List(page)) => self.draw_list(&mut pixmap, fonts, page, padding),
            None => self.draw_items(&mut pixmap, fonts),
        }
        self.draw_scrollbar(&mut pixmap);

        // (a popup is a window: its title is over the same colour)
        let edge = if self.popup {
            self.theme.background
        } else {
            self.theme.edge
        };
        fill(&mut pixmap, 0.0, 0.0, width, header, edge);
        self.draw_status_bar(&mut pixmap, fonts);
        self.draw_header(&mut pixmap, fonts, padding);
        self.draw_footer(&mut pixmap, fonts, padding);
        if self.popup {
            self.round_corners(&mut pixmap);
        }
        Some(pixmap)
    }

    /// The line at the edge of a band.
    fn draw_line(&self, pixmap: &mut Pixmap, y: f32, color: Rgba) {
        let width = self.width as f32;
        fill(pixmap, 0.0, y, width, self.metrics.line(), color);
    }

    /// Leave out what is past a popup's corners.
    fn round_corners(&self, pixmap: &mut Pixmap) {
        let (width, height) = (pixmap.width(), pixmap.height());
        let radius = self.metrics.radius();
        let path = rounded_rect(0.0, 0.0, width as f32, height as f32, radius);
        if let (Some(path), Some(mut mask)) = (path, tiny_skia::Mask::new(width, height)) {
            let rule = tiny_skia::FillRule::Winding;
            mask.fill_path(&path, rule, true, Transform::identity());
            pixmap.apply_mask(&mask);
        }
    }

    /// Where the shown entries are among all of them, when they scroll.
    fn draw_scrollbar(&self, pixmap: &mut Pixmap) {
        let (top, bottom) = self.list_area();
        let track = bottom - top;
        let content = self.content_height();
        if content <= track + 0.5 {
            return;
        }
        let width = self.width as f32;
        let bar = (width * 0.006).max(3.0);
        let length = track * track / content;
        let at = top + track * self.scroll / content;
        fill(
            pixmap,
            width - bar,
            at,
            bar,
            length,
            self.text.color.with_alpha(SCROLLBAR_ALPHA),
        );
    }

    /// The status line, and the time played at its left, if there is room.
    fn draw_status_bar(&self, pixmap: &mut Pixmap, fonts: &mut Fonts) {
        let line = &self.status_line;
        let right = line.draw(pixmap, fonts, &self.status_bar, self.width as f32);
        if let Some(played) = &self.status_bar.play_time {
            let gap = line.icon_size * STATUS_GAP;
            let left = line.margin + line.icon_size + gap * 0.5;
            let room = right - gap - left;
            // (without room for all of it, better none)
            if fonts.measure(&line.font, played) * MIN_FIT > room {
                return;
            }
            let (font, played) = fonts.fit(&line.font, played, room, MIN_FIT);
            let at = (line.margin, line.icon_top());
            draw_icon(pixmap, Icon::Timer, line.icon_size, at, line.color);
            let area = TextBox {
                x: left,
                y: line.top,
                width: fonts.measure(&font, &played) + 1.0,
                height: line.font.line_height,
                align: Align::Left,
            };
            fonts.draw(pixmap, &font, &played, area, line.color);
        }
    }

    /// The header: the title (after a back button on a page), and the disc
    /// line under it.
    fn draw_header(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, padding: f32) {
        let title = self.header_title();
        let (top, height) = (self.title_top(), self.metrics.title_height());
        if let Some(emblem) = self.emblem.filter(|_| title.is_empty()) {
            self.draw_emblem(pixmap, emblem, (top, height));
        }
        let color = self.title_element.color;
        let mut left = padding;
        if self.page.is_some() {
            let button = self.metrics.back_button();
            let middle = top + height / 2.0;
            let disc = color.with_alpha(BUTTON_ALPHA);
            fill_circle(pixmap, (left + button / 2.0, middle), button / 2.0, disc);
            let size = (button * BACK_ARROW).round();
            let at = (left + (button - size) / 2.0, middle - size / 2.0);
            draw_icon(pixmap, Icon::ArrowLeft, size, at, color);
            left += (button * AFTER_BACK).round();
        }
        let width = (self.width as f32 - padding - left).max(1.0);
        let (font, title) = fonts.fit(
            &self.title_element.font,
            &title.to_uppercase(),
            width,
            MIN_FIT,
        );
        let area = TextBox {
            x: left,
            y: top,
            width,
            height,
            align: if self.popup {
                Align::Center
            } else {
                Align::Left
            },
        };
        fonts.draw(pixmap, &font, &title, area, color);
        if let Some(status) = self.status_line() {
            let line = self.small.font.line_height;
            let y = self.header_height() - self.metrics.title_gap() / 2.0 - line;
            let inner = self.width as f32 - 2.0 * padding;
            self.draw_status(pixmap, fonts, status, (padding, y, inner));
        }
    }

    /// The emblem in the title's place and colour, centred in the box
    /// (`at`: its top and height), no wider than `EMBLEM_WIDTH` of the panel.
    fn draw_emblem(&self, pixmap: &mut Pixmap, emblem: Icon, at: (f32, f32)) {
        let (top, height) = at;
        let size = (height * EMBLEM_HEIGHT)
            .min(self.width as f32 * EMBLEM_WIDTH / emblem.aspect())
            .round()
            .max(1.0);
        if let Some(image) = emblem.render(size as u32, self.title_element.color) {
            let x = (self.width as i32 - image.width() as i32) / 2;
            let y = (top + (height - size) / 2.0).round() as i32;
            crate::ui::blit(pixmap, &image, (x, y));
        }
    }

    /// The status line: the disc icon and the text, centred together.
    fn draw_status(
        &self,
        pixmap: &mut Pixmap,
        fonts: &mut Fonts,
        status: &str,
        at: (f32, f32, f32),
    ) {
        let (padding, y, inner) = at;
        let height = self.small.font.line_height;
        let color = self.small.color;
        let icon_size = (self.small.letter_height * ROW_ICON).round().max(1.0);
        let gap = icon_size * 0.4;
        let (font, status) = fonts.fit(&self.small.font, status, inner - icon_size - gap, 0.8);
        let text_width = fonts.measure(&font, &status);
        let left = padding;
        draw_icon(
            pixmap,
            Icon::Disc,
            icon_size,
            (left, y + (height - icon_size) / 2.0),
            color,
        );
        fonts.draw(
            pixmap,
            &font,
            &status,
            TextBox {
                x: left + icon_size + gap,
                y,
                width: text_width + 1.0,
                height,
                align: Align::Left,
            },
            color,
        );
    }

    /// The background of a row: the selected one is in the accent colour (and
    /// fills with its text's as it is held), the one under the pointer has a
    /// faint highlight.
    fn draw_row_background(&self, pixmap: &mut Pixmap, target: Target, y: f32, height: f32) {
        let width = self.width as f32;
        let accent = self.theme.accent;
        if target == self.selected {
            fill(pixmap, 0.0, y, width, height, accent);
            if let Some(progress) = self.hold {
                let color = self.theme.accent_text.with_alpha(HOLD_ALPHA);
                fill(pixmap, 0.0, y, width * progress, height, color);
            }
        } else if self.hovered == Some(target) {
            let color = accent.with_alpha(HOVER_ALPHA);
            fill(pixmap, 0.0, y, width, height, color);
        }
    }

    /// The separator over a row (and under the last one).
    fn separator(&self, pixmap: &mut Pixmap, y: f32) {
        let width = self.width as f32;
        fill(pixmap, 0.0, y, width, 1.0, self.theme.separator);
    }

    /// The colour of a row's text and icons.
    fn row_color(&self, target: Target, enabled: bool) -> Rgba {
        let color = if target == self.selected {
            self.theme.accent_text
        } else {
            self.text.color
        };
        if enabled {
            color
        } else {
            color.with_alpha(DISABLED_ALPHA)
        }
    }

    /// The rows of the current page shown, at least in part: their indices
    /// and where the first one starts.
    fn shown_rows(&self) -> (std::ops::Range<usize>, f32) {
        let (top, bottom) = self.list_area();
        let pitch = self.pitch();
        let first = (self.scroll / pitch).floor() as usize;
        let last = (((self.scroll + bottom - top) / pitch).ceil() as usize).min(self.count());
        (
            first..last.max(first),
            top + first as f32 * pitch - self.scroll,
        )
    }

    /// An entry at `y`: its icon, its text in one line and its arrow.
    fn draw_entry(
        &self,
        pixmap: &mut Pixmap,
        fonts: &mut Fonts,
        (target, y): (Target, f32),
        entry: &Entry,
    ) {
        let height = self.row_height();
        self.draw_row_background(pixmap, target, y, height);
        self.separator(pixmap, y);
        let color = self.row_color(target, entry.enabled);
        let padding = self.metrics.row_padding();
        let mut left = padding;
        let mut right = self.width as f32 - padding;
        let size = self.row_icon();
        if let Some(icon) = entry.icon {
            let at = (left, y + (height - size) / 2.0);
            draw_icon(pixmap, icon, size, at, color);
        }
        if entry.icon_room {
            left += size + self.icon_gap();
        }
        if entry.arrow {
            let size = self.text.letter_height.round();
            right -= size;
            let at = (right, y + (height - size) / 2.0);
            draw_icon(pixmap, Icon::Arrow, size, at, color);
        }
        let width = (right - left).max(1.0);
        let label = entry.label.to_uppercase();
        let (font, label) = fonts.fit(&self.text.font, &label, width, MIN_FIT);
        let area = TextBox {
            x: left,
            y,
            width,
            height,
            align: Align::Left,
        };
        fonts.draw(pixmap, &font, &label, area, color);
    }

    /// The main entries.
    fn draw_items(&self, pixmap: &mut Pixmap, fonts: &mut Fonts) {
        let (rows, mut y) = self.shown_rows();
        for index in rows {
            let item = &self.items[index];
            let entry = Entry {
                label: &item.label,
                icon: Icon::for_action(item.action).filter(|_| self.icons),
                icon_room: self.icons,
                arrow: matches!(item.action, MenuAction::States(_) | MenuAction::Power),
                enabled: item.enabled,
            };
            self.draw_entry(pixmap, fonts, (Target::Item(index), y), &entry);
            y += self.pitch();
        }
        self.separator(pixmap, y);
    }

    /// A page of choices: a check mark (in the icons' column) on the current
    /// one, and small titles over the groups of rows.
    fn draw_list(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, page: &ListPage, padding: f32) {
        let width = self.width as f32;
        let height = self.row_height();
        let (rows, mut y) = self.shown_rows();
        for index in rows {
            let row = &page.rows[index];
            match row.kind {
                RowKind::Header => {
                    fill(pixmap, 0.0, y, width, height, self.theme.group_band);
                    self.separator(pixmap, y);
                    let area = TextBox {
                        x: padding,
                        y,
                        width: width - 2.0 * padding,
                        height,
                        align: Align::Left,
                    };
                    let label = row.label.to_uppercase();
                    let (font, label) = fonts.fit(&self.group.font, &label, area.width, MIN_FIT);
                    fonts.draw(pixmap, &font, &label, area, self.group.color);
                }
                RowKind::Choice { checked, enabled } => {
                    let entry = Entry {
                        label: &row.label,
                        icon: row
                            .icon
                            .filter(|_| self.icons)
                            .or(checked.then_some(Icon::Check)),
                        icon_room: true,
                        arrow: false,
                        enabled,
                    };
                    self.draw_entry(pixmap, fonts, (Target::Item(index), y), &entry);
                }
            }
            y += height;
        }
        self.separator(pixmap, y);
    }

    /// What is pinned at the bottom: the sliders, then the help.
    fn draw_footer(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, padding: f32) {
        let width = self.width as f32;
        let height = self.row_height();
        let mut y = self.list_area().1;
        if self.footer_shown() {
            let all = height * self.sliders.len() as f32;
            fill(pixmap, 0.0, y, width, all, self.theme.background);
            for (index, slider) in self.sliders.iter().enumerate() {
                self.draw_slider_row(pixmap, (index, y), slider, padding);
                y += height;
            }
        }
        fill(pixmap, 0.0, y, width, self.help_height(), self.theme.edge);
        self.draw_line(pixmap, y, self.theme.edge_line);
        self.draw_help(pixmap, fonts, y);
    }

    /// A slider's row: its icon and its track.
    fn draw_slider_row(
        &self,
        pixmap: &mut Pixmap,
        (index, y): (usize, f32),
        slider: &MenuItem,
        padding: f32,
    ) {
        let height = self.row_height();
        let target = Target::Slider(index);
        self.draw_row_background(pixmap, target, y, height);
        self.separator(pixmap, y);
        let color = self.row_color(target, slider.enabled);
        let value = slider.value.unwrap_or_default();
        let icon = match slider.action {
            MenuAction::Slider(SliderKind::Volume) if slider.muted => Icon::VolumeX,
            MenuAction::Slider(SliderKind::Volume) => Icon::volume(value),
            _ => Icon::Sun,
        };
        let size = self.row_icon();
        let at = (padding, y + (height - size) / 2.0);
        draw_icon(pixmap, icon, size, at, color);
        // (over the accent, the accent would not show)
        let accent = if target == self.selected {
            color
        } else {
            self.theme.accent
        };
        // muted: the slider faded, its value kept
        let colors = if slider.muted {
            let faded = |color: Rgba| color.with_alpha(DISABLED_ALPHA);
            (faded(color), faded(accent))
        } else {
            (color, accent)
        };
        self.draw_slider(pixmap, value, (y, height), colors);
    }

    /// The help prompts in the band at `y`, as retrostation's `HelpComponent`:
    /// the last ones are left out when they do not all fit.
    fn draw_help(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, y: f32) {
        let height = self.help_height();
        let Element {
            font,
            letter_height,
            color,
        } = &self.help_element;
        let size = (letter_height * HELP_GLYPH).round();
        let gap = self.metrics.help_gap();
        let set = &self.theme.interface.button_glyphs;
        let mut x = self.metrics.help_left();
        for prompt in &self.help {
            let glyph = prompt
                .glyph
                .render(set, size as u32, self.theme.status.color);
            let after = x + glyph.as_ref().map_or(0.0, |glyph| glyph.width() as f32) + gap;
            let label = prompt.label.to_uppercase();
            let width = fonts.measure(font, &label).ceil() + 1.0;
            if after + width > self.width as f32 {
                break;
            }
            if let Some(glyph) = glyph {
                let top = y + (height - size) / 2.0;
                crate::ui::blit(pixmap, &glyph, (x.round() as i32, top.round() as i32));
            }
            let area = TextBox {
                x: after,
                y,
                width,
                height,
                align: Align::Left,
            };
            fonts.draw(pixmap, font, &label, area, *color);
            x = after + width + 2.0 * gap;
        }
    }

    /// A slider like the Switch's: a thin track, filled in the accent up to the value, with a
    /// round knob.
    fn draw_slider(&self, pixmap: &mut Pixmap, value: f32, row: (f32, f32), colors: (Rgba, Rgba)) {
        let (y, height) = row;
        let (color, accent) = colors;
        let (start, end) = self.track();
        let middle = y + height / 2.0;
        let thickness = (height * TRACK_THICKNESS).max(3.0).round();
        let knob = (height * KNOB_RADIUS).max(6.0);
        let filled = start + (end - start) * value.clamp(0.0, 1.0);
        fill(
            pixmap,
            filled,
            middle - thickness / 2.0,
            end - filled,
            thickness,
            color.with_alpha(TRACK_ALPHA),
        );
        fill(
            pixmap,
            start,
            middle - thickness / 2.0,
            filled - start,
            thickness,
            accent,
        );
        fill_circle(pixmap, (filled, middle), knob, color);
    }

    /// The save state slots: preview on the left, slot and date on the right.
    fn draw_slots(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, page: &SlotPage, padding: f32) {
        let width = self.width as f32;
        let row = self.slot_height();
        let margin = row * PREVIEW_MARGIN;
        let (preview_width, preview_height) = self.preview_size();
        let text_x = padding + preview_width + padding;
        let text_width = (width - text_x - padding).max(1.0);

        let (rows, first_y) = self.shown_rows();
        let first = rows.start;
        for index in rows {
            let slot = &page.slots[index];
            let y = first_y + (index - first) as f32 * row;
            let target = Target::Item(index);
            self.draw_row_background(pixmap, target, y, row);
            self.separator(pixmap, y);
            let color = self.row_color(target, slot.enabled);

            let frame = (padding, y + margin, preview_width, preview_height);
            match &slot.preview {
                Some(preview) => draw_fitted(pixmap, preview, frame),
                None => fill(
                    pixmap,
                    frame.0,
                    frame.1,
                    frame.2,
                    frame.3,
                    color.with_alpha(EMPTY_PREVIEW_ALPHA),
                ),
            }

            let middle = y + row / 2.0;
            let (label_font, label) = fonts.fit(
                &self.text.font,
                &slot.label.to_uppercase(),
                text_width,
                MIN_FIT,
            );
            fonts.draw(
                pixmap,
                &label_font,
                &label,
                TextBox {
                    x: text_x,
                    y: middle - self.text.font.line_height,
                    width: text_width,
                    height: self.text.font.line_height,
                    align: Align::Left,
                },
                color,
            );
            let (detail_font, detail) =
                fonts.fit(&self.small.font, &slot.detail, text_width, MIN_FIT);
            fonts.draw(
                pixmap,
                &detail_font,
                &detail,
                TextBox {
                    x: text_x,
                    y: middle,
                    width: text_width,
                    height: self.small.font.line_height,
                    align: Align::Left,
                },
                color,
            );
        }
    }
}

/// The first row of a page of choices that can be selected (0 when none).
fn first_choice(page: &ListPage) -> usize {
    page.rows
        .iter()
        .position(|row| row.kind != RowKind::Header)
        .unwrap_or(0)
}

/// A filled circle.
fn fill_circle(pixmap: &mut Pixmap, centre: (f32, f32), radius: f32, color: Rgba) {
    if let Some(path) = PathBuilder::from_circle(centre.0, centre.1, radius) {
        fill_path(pixmap, &path, color);
    }
}

pub(super) fn fill_path(pixmap: &mut Pixmap, path: &tiny_skia::Path, color: Rgba) {
    let mut paint = Paint::default();
    paint.set_color(color.to_color());
    paint.anti_alias = true;
    pixmap.fill_path(
        path,
        &paint,
        tiny_skia::FillRule::Winding,
        Transform::identity(),
        None,
    );
}

/// A rectangle with rounded corners.
pub(super) fn rounded_rect(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
) -> Option<tiny_skia::Path> {
    let r = radius.min(width / 2.0).min(height / 2.0);
    let (right, bottom) = (x + width, y + height);
    let mut builder = PathBuilder::new();
    builder.move_to(x + r, y);
    builder.line_to(right - r, y);
    builder.quad_to(right, y, right, y + r);
    builder.line_to(right, bottom - r);
    builder.quad_to(right, bottom, right - r, bottom);
    builder.line_to(x + r, bottom);
    builder.quad_to(x, bottom, x, bottom - r);
    builder.line_to(x, y + r);
    builder.quad_to(x, y, x + r, y);
    builder.close();
    builder.finish()
}

/// An icon, `size` pixels square, at `at` (its top left corner).
pub(super) fn draw_icon(pixmap: &mut Pixmap, icon: Icon, size: f32, at: (f32, f32), color: Rgba) {
    if let Some(image) = icon.render(size as u32, color) {
        crate::ui::blit(pixmap, &image, (at.0.round() as i32, at.1.round() as i32));
    }
}

/// The order of the sliders, when there are both.
const fn slider_order(kind: SliderKind) -> u8 {
    match kind {
        SliderKind::Brightness => 0,
        SliderKind::Volume => 1,
    }
}

/// Draw an image scaled to fit a frame (x, y, width, height), centred; one
/// already that size (give or take the rounding) as it is.
fn draw_fitted(pixmap: &mut Pixmap, image: &Pixmap, frame: (f32, f32, f32, f32)) {
    let (x, y, width, height) = frame;
    let scale = (width / image.width() as f32).min(height / image.height() as f32);
    let left = x + (width - image.width() as f32 * scale) / 2.0;
    let top = y + (height - image.height() as f32 * scale) / 2.0;
    if (scale - 1.0).abs() < FITTED {
        let left = x + (width - image.width() as f32) / 2.0;
        let top = y + (height - image.height() as f32) / 2.0;
        crate::ui::blit(pixmap, image, (left.round() as i32, top.round() as i32));
        return;
    }
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    pixmap.draw_pixmap(
        0,
        0,
        image.as_ref(),
        &paint,
        Transform::from_row(scale, 0.0, 0.0, scale, left, top),
        None,
    );
}

/// An image scaled (up or down) to fit a frame, to be drawn as it is.
fn scaled_to_fit(image: &Pixmap, width: f32, height: f32) -> Option<Pixmap> {
    let scale = (width / image.width() as f32).min(height / image.height() as f32);
    let side = |side: u32| ((side as f32 * scale).round() as u32).max(1);
    let mut scaled = Pixmap::new(side(image.width()), side(image.height()))?;
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    scaled.draw_pixmap(
        0,
        0,
        image.as_ref(),
        &paint,
        Transform::from_scale(scale, scale),
        None,
    );
    Some(scaled)
}

fn fill(pixmap: &mut Pixmap, x: f32, y: f32, width: f32, height: f32, color: Rgba) {
    if let Some(rect) = Rect::from_xywh(x, y, width, height) {
        let mut paint = Paint::default();
        paint.set_color(color.to_color());
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (u32, u32) = (1920, 1080);

    fn panel(theme: &MenuTheme) -> (Panel, Fonts) {
        let styles = [&theme.text, &theme.text_small, &theme.help];
        let mut fonts = Fonts::new(styles.map(|style| style.font.as_path()), "en");
        let items = [EmuAction::Reset, EmuAction::Menu]
            .map(|action| MenuItem::new("Entry".into(), MenuAction::Emulator(action)));
        let panel = Panel::new(theme, SCREEN, &mut fonts, "A game", items.into());
        (panel, fonts)
    }

    #[test]
    fn the_bands_and_the_entries_are_where_retrostation_has_them() {
        let theme = MenuTheme::default();
        let (panel, mut fonts) = panel(&theme);
        let pixmap = panel.render(&mut fonts, SCREEN.1, None).unwrap();
        // at the right end, where there is no text
        let color = |y| {
            let pixel = pixmap.pixel(pixmap.width() - 4, y).unwrap();
            Rgba(u32::from_be_bytes([
                pixel.red(),
                pixel.green(),
                pixel.blue(),
                pixel.alpha(),
            ]))
        };
        assert_eq!((color(0), color(140)), (theme.edge, theme.edge));
        assert_eq!((color(142), color(196)), (theme.accent, theme.accent));
        assert_eq!(
            (color(198), color(252)),
            (theme.background, theme.background)
        );
        assert_eq!((color(1014), color(1079)), (theme.background, theme.edge));
    }

    #[test]
    fn a_pointer_is_over_what_is_drawn_there() {
        let (mut panel, _) = panel(&MenuTheme::default());
        panel.set_slider(SliderKind::Volume, "", 0.5, false);
        let at = |y| panel.target_at(10.0, y);
        assert_eq!(at(100.0), None, "the title");
        assert_eq!(at(150.0), Some(Target::Item(0)));
        assert_eq!(at(200.0), Some(Target::Item(1)));
        assert_eq!(at(300.0), None, "under the last entry");
        assert_eq!(at(1000.0), Some(Target::Slider(0)));
        assert_eq!(at(1050.0), None, "the help");
    }
}
