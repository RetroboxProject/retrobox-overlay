//! The side menu, laid out and coloured like EmulationStation's game options
//! menu (`GuiGameOptions` with side menus: full height, slid in from an edge).
//!
//! Sizes follow ES: the width is half the screen or 33 times the width of an
//! "S" in the menu font, whichever is smaller, but at least a third of the
//! screen; the header is the title font's letter height plus ES's title
//! padding (`TITLE_VERT_PADDING` and friends in `MenuComponent.h`); a row is
//! one line of the menu font. Font sizes are the theme's, scaled from ES's
//! screen to this one.
//!
//! Above the header, a status line like the Switch's: the time (when the
//! clock is the small one), the network and the battery. At the bottom,
//! pinned (they do not scroll, and hide while a page is open): the
//! sliders (the brightness, the volume), as tall as an entry: their icon
//! and a thin track with a knob, like the Switch's. The selected entry has
//! a border in the accent colour. The entries between the
//! header and those scroll when they do not all fit (smoothly when dragged).
//! A page can take the entries' place: the save states' slots, or a list of
//! choices (the audio outputs and profiles, the System page).
//! Every size is in proportion to the screen's height, scaled to its density
//! (`dpi`): a small, dense screen gets a larger menu than a TV.

use cosmic_text::Align;
use tiny_skia::{FilterQuality, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Transform};

use super::glyphs::{Glyph, GlyphSet};
use super::icons::Icon;
use super::text::{FontRef, Fonts, TextBox};
use crate::emulator::EmuAction;
use crate::savestates::{SLOTS, StateMode};
use crate::system::SliderKind;
use crate::system::power::PowerAction;
use crate::system::status::Status;
use crate::theme::{FontSpec, MenuTheme, Rgba, TextStyle};

/// The least the list scrolls by (pixels): less is not worth a frame.
pub const MIN_SCROLL: f32 = 0.5;

// MenuComponent.h / Font.h, as fractions of the screen height
const TITLE_VERT_PADDING: f32 = 0.03;
const SUBTITLE_VERT_PADDING: f32 = 0.012;
/// The system menu's emblem (see `Panel::emblem`): how much of the title's
/// box it fills, and of the panel's width at most.
const EMBLEM_HEIGHT: f32 = 0.8;
const EMBLEM_WIDTH: f32 = 0.3;
pub(super) const FONT_SIZE_SMALL: f32 = 0.0183;
pub(super) const FONT_SIZE_MEDIUM: f32 = 0.0232;
const FONT_SIZE_LARGE: f32 = 0.028;
/// The back arrow of a page, relative to the title's capitals.
const BACK_ARROW: f32 = 1.2;
const LINE_SPACING: f32 = 1.5;
/// The panel's width, relative to the screen's height (and to its width as a least).
const WIDTH_OF_HEIGHT: f32 = 0.4634;
const WIDTH_OF_WIDTH: f32 = 0.3;
/// The height of an entry and of a slider's row (without its separator), relative to the
/// screen's height: 60 on the 820 of the design this look follows.
const ROW_HEIGHT: f32 = 0.0732;
/// The space at each side of the entries, and the entry's own padding, relative to the
/// screen's height.
const SIDE_MARGIN: f32 = 0.0171;
const ROW_PADDING: f32 = 0.0195;
/// The border of the selected entry, relative to the screen's height (at least 2 pixels).
const BORDER: f32 = 0.0037;
/// How much of the text's colour the selected entry's background has.
const SELECTED_FILL: f32 = 0.1;
/// Opacity of the mouse hover highlight: the selector colour, faint.
pub(super) const HOVER_ALPHA: u8 = 0x50;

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

/// The icons' size, relative to the height of the text's capital letters.
const ICON_SCALE: f32 = 1.35;
/// The status line (time, network, battery) next to the small text: larger.
const STATUS_SCALE: f32 = 1.25;
/// The AM/PM marker, next to the time.
const MERIDIEM_SCALE: f32 = 0.7;
/// Half the height of the digits, relative to the font's size (Nunito Sans's
/// capitals and digits are 0.705 em tall).
const HALF_DIGIT: f32 = 0.355;
/// A slot's margin above and below its preview, part of its row's height.
const PREVIEW_MARGIN: f32 = 0.1;
/// How far from its frame's size an image may be and still be drawn as it
/// is (rounding its sides to whole pixels makes it up to one off).
const FITTED: f32 = 0.02;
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

/// How the status line is drawn (the menu's, the task screen's): the
/// small text, larger, and icons to match.
#[derive(Debug, Clone)]
pub(super) struct StatusLine {
    font: FontRef,
    icon_size: f32,
    color: Rgba,
}

impl StatusLine {
    fn of_small(small: &Element) -> Self {
        Self {
            font: FontRef {
                size: small.font.size * STATUS_SCALE,
                line_height: small.font.line_height * STATUS_SCALE,
                ..small.font.bold()
            },
            icon_size: (small.letter_height * STATUS_SCALE * ICON_SCALE)
                .round()
                .max(1.0),
            color: small.style.color,
        }
    }

    /// Its height.
    pub(super) fn height(&self) -> f32 {
        self.font.line_height
    }

    /// The empty space above the digits in its line: it is not part of the
    /// margin the line is placed at (a third of what is left around them:
    /// they sit lower than the middle of the line).
    pub(super) fn lead(&self) -> f32 {
        ((self.font.line_height - 2.0 * HALF_DIGIT * self.font.size) / 3.0).max(0.0)
    }

    /// The space above it, on a screen this high (the menu's).
    pub(super) fn margin(screen_height: f32) -> f32 {
        (screen_height * SIDE_MARGIN).round()
    }

    /// Where its icons go, for a row at `top`: (top, size); the icons
    /// centred on the digits' ink, not on the line.
    fn icons(&self, fonts: &mut Fonts, top: f32) -> (f32, f32) {
        let row = self.font.line_height;
        let middle = fonts
            .ink_middle(&self.font, "0123456789", row)
            .unwrap_or(row / 2.0);
        (
            (top + middle - self.icon_size / 2.0).round(),
            self.icon_size,
        )
    }

    /// Draw the battery, the network and the time, right to left from
    /// `right`, on the row at `top`; where they end (their left).
    pub(super) fn draw(
        &self,
        pixmap: &mut Pixmap,
        fonts: &mut Fonts,
        bar: &StatusBar,
        (right, top): (f32, f32),
    ) -> f32 {
        let font = &self.font;
        let row = font.line_height;
        let (icon_top, icon_size) = self.icons(fonts, top);
        let gap = icon_size * 0.6;
        let color = self.color;
        let mut right = right;
        let text = |pixmap: &mut Pixmap, fonts: &mut Fonts, right: &mut f32, text: &str| {
            let width = fonts.measure(font, text) + 1.0;
            *right -= width;
            fonts.draw(
                pixmap,
                font,
                text,
                TextBox {
                    x: *right,
                    y: top,
                    width,
                    height: row,
                    align: Align::Right,
                },
                color,
            );
        };
        if let Some(battery) = bar.status.battery {
            if bar.battery_percent {
                text(pixmap, fonts, &mut right, &format!("{}%", battery.percent));
                right -= icon_size * 0.25;
            }
            if let Some(image) = super::battery::render(
                battery.percent,
                battery.charging,
                icon_size,
                color.to_color(),
            ) {
                right -= image.width() as f32;
                crate::ui::blit(
                    pixmap,
                    &image,
                    (right.round() as i32, icon_top.round() as i32),
                );
            }
            right -= gap;
        }
        if let Some(network) = bar.status.network {
            right -= icon_size;
            draw_icon(
                pixmap,
                Icon::network(network),
                icon_size,
                (right, icon_top),
                color,
            );
            right -= gap;
        }
        if let Some(time) = &bar.time {
            if let Some(meridiem) = &bar.meridiem {
                // smaller, on the time's baseline
                let small = FontRef {
                    size: font.size * MERIDIEM_SCALE,
                    line_height: font.line_height * MERIDIEM_SCALE,
                    ..font.clone()
                };
                let middle = |fonts: &mut Fonts, font: &FontRef| {
                    fonts
                        .ink_middle(font, "0123456789", font.line_height)
                        .unwrap_or(font.line_height / 2.0)
                };
                let drop = middle(fonts, font) - middle(fonts, &small)
                    + HALF_DIGIT * (font.size - small.size);
                let width = fonts.measure(&small, meridiem) + 1.0;
                right -= width;
                fonts.draw(
                    pixmap,
                    &small,
                    meridiem,
                    TextBox {
                        x: right,
                        y: top + drop,
                        width,
                        height: small.line_height,
                        align: Align::Right,
                    },
                    color,
                );
                right -= icon_size * 0.2;
            }
            text(pixmap, fonts, &mut right, time);
        }
        right
    }
}

/// A slider's track and knob, relative to the screen's height (a 6 px track and a 22 px knob
/// on the 820 of the design this look follows).
const TRACK_THICKNESS: f32 = 0.0073;
const KNOB_RADIUS: f32 = 0.0134;
/// The entries' icon, relative to the screen's height (22 on the design's 820).
const ROW_ICON: f32 = 0.0268;
/// The space between an entry's icon and its text, relative to the screen's height.
const ICON_TEXT_GAP: f32 = 0.0146;
/// The help strip's height, its glyphs, and the spaces after a glyph and between prompts,
/// relative to the screen's height.
const HELP_HEIGHT: f32 = 0.0683;
const HELP_GLYPH: f32 = 0.0268;
const HELP_GAP: f32 = 0.0098;
const HELP_SPACE: f32 = 0.0244;
/// The slider's icon, relative to the screen's height, and the space after it.
const SLIDER_ICON: f32 = 0.0293;
const SLIDER_GAP: f32 = 0.0195;
/// Opacity of the part of a slider's track past its value.
pub(super) const TRACK_ALPHA: u8 = 0x50;

/// What can be highlighted: an entry of the scrolling list (a slot on a
/// save state page) or a slider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Item(usize),
    Slider(usize),
}

/// A text element of the theme at this screen's size.
#[derive(Debug, Clone)]
pub(super) struct Element {
    pub font: FontRef,
    pub letter_height: f32,
    pub style: TextStyle,
}

impl Element {
    pub(super) fn new(style: &TextStyle, scale: f32, default_size: f32) -> Self {
        let FontSpec {
            path,
            size,
            height,
            letter_height,
        } = style.font.clone();
        let size = if size > 0.0 {
            size * scale
        } else {
            default_size
        };
        let line_height = if height > 0.0 {
            height * scale
        } else {
            size * LINE_SPACING
        };
        let letter_height = if letter_height > 0.0 {
            letter_height * scale
        } else {
            size * 0.7
        };
        Self {
            font: FontRef {
                path,
                size,
                line_height,
                bold: false,
            },
            letter_height,
            style: style.clone(),
        }
    }
}

pub struct Panel {
    pub width: u32,
    screen_height: f32,
    /// The height the sizes are in proportion to: the screen's, scaled to the
    /// screen's density.
    unit: f32,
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
    /// How much taller than a line of text the main entries are.
    /// Whether the main entries show their icons.
    icons: bool,
    /// The help prompts, at the bottom (the last ones fit first), and whose glyphs they have.
    help: Vec<HelpPrompt>,
    glyphs: GlyphSet,
    /// What the header shows on the main page when there is no title (the
    /// system's menu): a controller, the Switch, or nothing.
    emblem: Option<Icon>,
    /// A popup in the middle of the screen (the power options): only the
    /// header and the entries, as tall as they are.
    popup: bool,
    /// A line about the game's state under the header (the disc in the
    /// drive), on the main page.
    status: Option<String>,
    background: Rgba,
    /// What the sliders are filled with.
    accent: Rgba,
    title_element: Element,
    text: Element,
    small: Element,
}

impl Panel {
    pub fn new(
        theme: &MenuTheme,
        screen: (u32, u32),
        density: f32,
        _fonts: &mut Fonts,
        title: &str,
        items: Vec<MenuItem>,
    ) -> Self {
        let (width, height) = (screen.0 as f32, screen.1 as f32);
        let scale = if theme.screen.height > 0 {
            height / theme.screen.height as f32
        } else {
            1.0
        } * density;
        let base = height * density;
        let mut title_element = Element::new(&theme.title, scale, base * FONT_SIZE_LARGE);
        title_element.font = title_element.font.bold();
        let text = Element::new(&theme.text, scale, base * FONT_SIZE_MEDIUM);
        let small = Element::new(&theme.text_small, scale, base * FONT_SIZE_SMALL);

        let panel_width = (width * WIDTH_OF_WIDTH)
            .max(height * density * WIDTH_OF_HEIGHT)
            .min(width);

        let mut panel = Self {
            width: panel_width.round() as u32,
            screen_height: height,
            unit: height * density,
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
            glyphs: GlyphSet::default(),
            emblem: None,
            popup: false,
            status: None,
            background: theme.background,
            accent: theme.accent,
            title_element,
            text,
            small,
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
        let slack = self.slider_height() * 0.3;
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

    /// The entries' icon size: larger with taller rows.
    fn row_icon(&self) -> f32 {
        (self.unit * ROW_ICON).round().max(1.0)
    }

    /// The horizontal span of the sliders' tracks: from after the icon to the
    /// end of the row's padding.
    fn track(&self) -> (f32, f32) {
        let start = self.margin()
            + self.padding()
            + (self.unit * SLIDER_ICON).round()
            + (self.unit * SLIDER_GAP).round();
        (start, self.width as f32 - self.margin() - self.padding())
    }

    /// The space at each side of the entries.
    fn margin(&self) -> f32 {
        (self.unit * SIDE_MARGIN).round()
    }

    /// The space between an entry's edge and what is in it.
    fn padding(&self) -> f32 {
        (self.unit * ROW_PADDING).round()
    }

    /// The thickness of the selected entry's border.
    fn border(&self) -> f32 {
        (self.unit * BORDER).round().max(2.0)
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
    pub fn set_help(&mut self, prompts: Vec<HelpPrompt>, glyphs: GlyphSet) -> bool {
        let changed = self.help != prompts || self.glyphs != glyphs;
        self.help = prompts;
        self.glyphs = glyphs;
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
        let height = self.header_height() + self.count() as f32 * self.pitch() + self.help_strip();
        height.min(self.screen_height).ceil() as u32
    }

    /// The height of a main entry, without its separator.
    pub fn row_height(&self) -> f32 {
        (self.unit * ROW_HEIGHT).round()
    }

    /// The height of a slider's row, without its separator: an entry's.
    fn slider_height(&self) -> f32 {
        self.row_height()
    }

    /// Whether the sliders show: not on a page.
    fn footer_shown(&self) -> bool {
        self.page.is_none() && !self.sliders.is_empty()
    }

    /// The height of the help strip, with the separator above (none without prompts).
    fn help_height(&self) -> f32 {
        if self.help.is_empty() {
            return 0.0;
        }
        self.help_strip()
    }

    /// The height the help strip takes when it is there.
    fn help_strip(&self) -> f32 {
        self.line() + (self.unit * HELP_HEIGHT).round()
    }

    /// The height of what is pinned at the bottom: the sliders, each with a
    /// separator above, then the help.
    fn footer_height(&self) -> f32 {
        let sliders = if self.footer_shown() {
            self.sliders.len() as f32 * (self.line() + self.slider_height())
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
            self.screen_height
        };
        let bottom = (end - self.footer_height()).max(top + 1.0);
        (top, bottom)
    }

    /// The height of a row of the current page, with its separator.
    fn pitch(&self) -> f32 {
        match self.page {
            Some(Page::Slots(_)) => self.slot_height(),
            _ => self.row_height() + self.line(),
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
        let index = ((y - bottom) / (self.line() + self.slider_height())) as usize;
        (index < self.sliders.len()).then_some(Target::Slider(index))
    }

    /// How many slot rows fit, with previews no larger than about a third of
    /// the panel's width.
    fn visible_slots(&self) -> usize {
        let free = self.screen_height - self.header_height();
        ((free / (self.width as f32 * 0.3)).floor() as usize).clamp(1, SLOTS.len())
    }

    /// The height of a slot row: the visible rows fill the panel.
    fn slot_height(&self) -> f32 {
        (self.screen_height - self.header_height()) / self.visible_slots() as f32
    }

    /// A slot's preview frame (width, height): 4:3, as tall as its row but
    /// for a margin above and below.
    fn preview_size(&self) -> (f32, f32) {
        let height = self.slot_height() * (1.0 - 2.0 * PREVIEW_MARGIN);
        (height * 4.0 / 3.0, height)
    }

    /// The thickness of the separators.
    fn line(&self) -> f32 {
        (self.unit / 540.0).max(1.0).round()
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

    /// The status line's height (0: nothing to show).
    fn status_bar_height(&self) -> f32 {
        // the sub-pages are not the menu's top: no status line there
        if self.status_bar.is_empty() || self.page.is_some() {
            0.0
        } else {
            let line = StatusLine::of_small(&self.small);
            line.height() + StatusLine::margin(self.unit) - line.lead()
        }
    }

    fn header_height(&self) -> f32 {
        self.status_bar_height() + self.title_height()
    }

    /// The title row's height: the title's capitals and the space around.
    fn title_row(&self) -> f32 {
        self.title_element.letter_height + self.unit * TITLE_VERT_PADDING
    }

    /// The space above the title when there is no status line over it.
    fn title_inset(&self) -> f32 {
        if self.has_title() && self.status_bar_height() == 0.0 {
            self.margin()
        } else {
            0.0
        }
    }

    /// The header without the status line: the title row (if any) and the
    /// disc line; with none of them, a margin under the status line.
    fn title_height(&self) -> f32 {
        let mut height = self.title_inset();
        if self.has_title() {
            height += self.title_row();
        }
        if self.status_line().is_some() {
            height += self.small.font.line_height + self.unit * SUBTITLE_VERT_PADDING;
        }
        if height == 0.0 && self.status_bar_height() > 0.0 {
            height = self.margin();
        }
        height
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
        pixmap.fill(self.background.to_color());

        let padding = self.margin() + self.padding();
        // the entries first: the header and the footer cover what scrolled
        // past them
        match &self.page {
            Some(Page::Slots(page)) => self.draw_slots(&mut pixmap, fonts, page, padding),
            Some(Page::List(page)) => self.draw_list(&mut pixmap, fonts, page, padding),
            None => self.draw_items(&mut pixmap, fonts, padding),
        }
        self.draw_scrollbar(&mut pixmap);

        let header = self.header_height();
        fill(&mut pixmap, 0.0, 0.0, width, header, self.background);
        let bar = self.status_bar_height();
        if bar > 0.0 {
            self.draw_status_bar(&mut pixmap, fonts, self.margin(), bar);
        }
        self.draw_header(&mut pixmap, fonts, padding, (bar, header - bar));
        fill(
            &mut pixmap,
            0.0,
            header - self.line(),
            width,
            self.line(),
            self.text.style.separator_color,
        );
        if self.footer_height() > 0.0 {
            self.draw_footer(&mut pixmap, fonts, padding);
        }
        Some(pixmap)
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
            self.text.style.selector_color,
        );
    }

    /// The status line: the time, then the network's and the battery's
    /// icons (and the battery's percentage), aligned to the right; the time
    /// played on the left, in what is left.
    fn draw_status_bar(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, padding: f32, height: f32) {
        let line = StatusLine::of_small(&self.small);
        let top = height - line.height();
        let right = line.draw(
            pixmap,
            fonts,
            &self.status_bar,
            (self.width as f32 - padding, top),
        );
        if let Some(played) = &self.status_bar.play_time {
            let (icon_top, icon_size) = line.icons(fonts, top);
            let gap = icon_size * 0.6;
            let left = padding + icon_size + gap * 0.5;
            let (font, played) = fonts.fit(&line.font, played, right - gap - left, 0.7);
            draw_icon(
                pixmap,
                Icon::Timer,
                icon_size,
                (padding, icon_top),
                line.color,
            );
            let width = fonts.measure(&font, &played) + 1.0;
            fonts.draw(
                pixmap,
                &font,
                &played,
                TextBox {
                    x: left,
                    y: top,
                    width,
                    height: line.height(),
                    align: Align::Left,
                },
                line.color,
            );
        }
    }

    /// The header: the title, at the left (after a back arrow on a page),
    /// and the disc line under it, from `top`.
    fn draw_header(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, padding: f32, at: (f32, f32)) {
        let (top, _) = at;
        let inner = self.width as f32 - 2.0 * padding;
        let title = self.header_title();
        let mut y = top + self.title_inset();
        if self.has_title() {
            let row = self.title_row();
            if title.is_empty() {
                if let Some(emblem) = self.emblem {
                    self.draw_emblem(pixmap, emblem, (y, row));
                }
            } else {
                let color = self.title_element.style.color;
                let (mut x, mut room) = (padding, inner);
                if self.page.is_some() {
                    let size = (self.title_element.letter_height * BACK_ARROW).round();
                    draw_icon(
                        pixmap,
                        Icon::ArrowLeft,
                        size,
                        (x, y + (row - size) / 2.0),
                        color,
                    );
                    let step = size + (size * 0.5).round();
                    x += step;
                    room -= step;
                }
                let (font, title) = fonts.fit(&self.title_element.font, title, room, 0.6);
                fonts.draw(
                    pixmap,
                    &font,
                    &title,
                    TextBox {
                        x,
                        y,
                        width: room,
                        height: row,
                        align: Align::Left,
                    },
                    color,
                );
            }
            y += row;
        }
        if let Some(status) = self.status_line() {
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
        if let Some(image) = emblem.render(size as u32, self.title_element.style.color) {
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
        let color = self.small.style.color;
        let icon_size = (self.small.letter_height * ICON_SCALE).round().max(1.0);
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

    /// The background of a row: the selected one has a darker fill and a border in the
    /// selector's colour (and fills with the selector as it is held), the one under the
    /// pointer a faint highlight.
    fn draw_row_background(&self, pixmap: &mut Pixmap, target: Target, y: f32, height: f32) {
        let (x, width) = (self.margin(), self.width as f32 - 2.0 * self.margin());
        let style = &self.text.style;
        if target == self.selected {
            fill(
                pixmap,
                x,
                y,
                width,
                height,
                self.background.mix(style.color, SELECTED_FILL),
            );
            if let Some(progress) = self.hold {
                fill(
                    pixmap,
                    x,
                    y,
                    width * progress,
                    height,
                    style.selector_color.with_alpha(HOVER_ALPHA),
                );
            }
            let border = self.border();
            let color = style.selector_color;
            fill(pixmap, x, y, width, border, color);
            fill(pixmap, x, y + height - border, width, border, color);
            fill(pixmap, x, y + border, border, height - 2.0 * border, color);
            fill(
                pixmap,
                x + width - border,
                y + border,
                border,
                height - 2.0 * border,
                color,
            );
        } else if self.hovered == Some(target) {
            fill(
                pixmap,
                x,
                y,
                width,
                height,
                style.selector_color.with_alpha(HOVER_ALPHA),
            );
        }
    }

    /// The separator under a row, as wide as the rows.
    fn separator(&self, pixmap: &mut Pixmap, y: f32) {
        fill(
            pixmap,
            self.margin(),
            y,
            self.width as f32 - 2.0 * self.margin(),
            self.line(),
            self.text.style.separator_color,
        );
    }

    /// The colour of a row's text and icons.
    fn row_color(&self, target: Target, enabled: bool) -> Rgba {
        let style = &self.text.style;
        let color = if target == self.selected {
            style.selected_color
        } else {
            style.color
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

    /// The main entries, one line each.
    fn draw_items(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, padding: f32) {
        let width = self.width as f32;
        let inner = width - 2.0 * padding;
        let line = self.line();
        let row_height = self.row_height();
        let icon_size = self.row_icon();
        let text_x = if self.icons {
            padding + icon_size + self.icon_gap()
        } else {
            padding
        };
        let (rows, mut y) = self.shown_rows();
        for index in rows {
            let item = &self.items[index];
            let target = Target::Item(index);
            self.draw_row_background(pixmap, target, y, row_height);
            let color = self.row_color(target, item.enabled);
            if self.icons
                && let Some(icon) = Icon::for_action(item.action)
            {
                let top = y + (row_height - icon_size) / 2.0;
                draw_icon(pixmap, icon, icon_size, (padding, top), color);
            }
            let label_width = inner - (text_x - padding);
            let (font, label) = fonts.fit(&self.text.font, &item.label, label_width, 0.7);
            fonts.draw(
                pixmap,
                &font,
                &label,
                TextBox {
                    x: text_x,
                    y,
                    width: label_width.max(1.0),
                    height: row_height,
                    align: Align::Left,
                },
                color,
            );
            y += row_height;
            self.separator(pixmap, y);
            y += line;
        }
    }

    /// The space between an entry's icon and its text.
    fn icon_gap(&self) -> f32 {
        (self.unit * ICON_TEXT_GAP).round()
    }

    /// A page of choices: a check mark (in the icons' column) on the current
    /// one, and small titles over the groups of rows.
    fn draw_list(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, page: &ListPage, padding: f32) {
        let width = self.width as f32;
        let inner = width - 2.0 * padding;
        let line = self.line();
        let row_height = self.row_height();
        let icon_size = self.row_icon();
        let text_x = padding + icon_size + self.icon_gap();
        let (rows, mut y) = self.shown_rows();
        for index in rows {
            let row = &page.rows[index];
            let label = row.label.clone();
            match row.kind {
                RowKind::Header => {
                    // a band across the panel, its name on the left, bigger than the
                    // small text and in the entries' colour
                    fill(
                        pixmap,
                        self.margin(),
                        y,
                        width - 2.0 * self.margin(),
                        row_height,
                        self.text.style.separator_color,
                    );
                    let (font, label) = fonts.fit(&self.text.font.bold(), &label, inner, 0.7);
                    fonts.draw(
                        pixmap,
                        &font,
                        &label,
                        TextBox {
                            x: padding,
                            y,
                            width: inner,
                            height: row_height,
                            align: Align::Left,
                        },
                        self.text.style.color,
                    );
                }
                RowKind::Choice { checked, enabled } => {
                    let target = Target::Item(index);
                    self.draw_row_background(pixmap, target, y, row_height);
                    let color = self.row_color(target, enabled);
                    let icon = row
                        .icon
                        .filter(|_| self.icons)
                        .or(checked.then_some(Icon::Check));
                    if let Some(icon) = icon {
                        let top = y + (row_height - icon_size) / 2.0;
                        draw_icon(pixmap, icon, icon_size, (padding, top), color);
                    }
                    let label_width = inner - (text_x - padding);
                    let (font, label) = fonts.fit(&self.text.font, &label, label_width, 0.7);
                    fonts.draw(
                        pixmap,
                        &font,
                        &label,
                        TextBox {
                            x: text_x,
                            y,
                            width: label_width.max(1.0),
                            height: row_height,
                            align: Align::Left,
                        },
                        color,
                    );
                }
            }
            y += row_height;
            self.separator(pixmap, y);
            y += line;
        }
    }

    /// What is pinned at the bottom: the sliders, each under a separator.
    fn draw_footer(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, padding: f32) {
        let width = self.width as f32;
        let line = self.line();
        let mut y = self.list_area().1;
        fill(
            pixmap,
            0.0,
            y,
            width,
            self.screen_height - y,
            self.background,
        );
        let height = self.slider_height();
        let shown = if self.footer_shown() {
            self.sliders.as_slice()
        } else {
            &[]
        };
        for (index, slider) in shown.iter().enumerate() {
            self.separator(pixmap, y);
            y += line;
            let target = Target::Slider(index);
            self.draw_row_background(pixmap, target, y, height);
            let color = self.row_color(target, slider.enabled);
            let value = slider.value.unwrap_or_default();
            let icon = match slider.action {
                MenuAction::Slider(SliderKind::Volume) if slider.muted => Icon::VolumeX,
                MenuAction::Slider(SliderKind::Volume) => Icon::volume(value),
                _ => Icon::Sun,
            };
            let size = (self.unit * SLIDER_ICON).round();
            draw_icon(
                pixmap,
                icon,
                size,
                (padding, y + (height - size) / 2.0),
                color,
            );
            // muted: the slider faded, its value kept
            let (color, accent) = if slider.muted {
                let faded =
                    |color: Rgba| color.with_alpha(DISABLED_ALPHA.min((color.0 & 0xff) as u8));
                (faded(color), faded(color))
            } else {
                (color, self.accent)
            };
            self.draw_slider(pixmap, value, (y, height), (color, accent));
            y += height;
        }
        self.draw_help(pixmap, fonts, y);
    }

    /// The help prompts, right-aligned in a strip under a separator at `y`; the first ones
    /// are left out when they do not all fit.
    fn draw_help(&self, pixmap: &mut Pixmap, fonts: &mut Fonts, y: f32) {
        if self.help.is_empty() {
            return;
        }
        self.separator(pixmap, y);
        let top = y + self.line();
        let height = (self.unit * HELP_HEIGHT).round();
        let glyph = (self.unit * HELP_GLYPH).round();
        let gap = (self.unit * HELP_GAP).round();
        let space = (self.unit * HELP_SPACE).round();
        let font = &self.small.font;
        let labels: Vec<String> = self.help.iter().map(|p| sentence_case(&p.label)).collect();
        let widths: Vec<f32> = labels
            .iter()
            .map(|label| glyph + gap + fonts.measure(font, label).ceil())
            .collect();
        let room = self.width as f32 - 2.0 * (self.margin() + self.padding());
        // from the last prompt backwards while there is room
        let mut first = labels.len();
        let mut used = 0.0;
        while first > 0 {
            let next = used + widths[first - 1] + if used > 0.0 { space } else { 0.0 };
            if next > room && first < labels.len() {
                break;
            }
            used = next;
            first -= 1;
        }
        let mut x = self.width as f32 - self.margin() - self.padding() - used;
        for (prompt, (label, width)) in self.help.iter().zip(labels.iter().zip(&widths)).skip(first)
        {
            if let Some(image) =
                prompt
                    .glyph
                    .render(self.glyphs, glyph as u32, self.text.style.color)
            {
                let at = (
                    x.round() as i32,
                    (top + (height - glyph) / 2.0).round() as i32,
                );
                crate::ui::blit(pixmap, &image, at);
            }
            let label_width = width - glyph - gap;
            fonts.draw(
                pixmap,
                font,
                label,
                TextBox {
                    x: x + glyph + gap,
                    y: top,
                    width: label_width + 1.0,
                    height,
                    align: Align::Left,
                },
                self.small.style.color,
            );
            x += width + space;
        }
    }

    /// A slider like the Switch's: a thin track, filled in the accent up to the value, with a
    /// round knob.
    fn draw_slider(&self, pixmap: &mut Pixmap, value: f32, row: (f32, f32), colors: (Rgba, Rgba)) {
        let (y, height) = row;
        let (color, accent) = colors;
        let (start, end) = self.track();
        let middle = y + height / 2.0;
        let thickness = (self.unit * TRACK_THICKNESS).max(3.0).round();
        let knob = (self.unit * KNOB_RADIUS).max(6.0);
        let filled = start + (end - start) * value.clamp(0.0, 1.0);
        fill(
            pixmap,
            filled,
            middle - thickness / 2.0,
            end - filled,
            thickness,
            color.with_alpha(TRACK_ALPHA.min((color.0 & 0xff) as u8)),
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
        let line = self.line();
        let row = self.slot_height();
        let style = &self.text.style;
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
            self.draw_row_background(pixmap, target, y, row - line);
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
                    style.color.with_alpha(EMPTY_PREVIEW_ALPHA),
                ),
            }

            let middle = y + row / 2.0;
            let (label_font, label) =
                fonts.fit(&self.text.font, &slot.label.to_uppercase(), text_width, 0.7);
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
            let (detail_font, detail) = fonts.fit(&self.small.font, &slot.detail, text_width, 0.7);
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
            fill(
                pixmap,
                0.0,
                y + row - line,
                width,
                line,
                style.separator_color,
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

/// "CLOSE" as "Close": the translations come in ES's capitals.
fn sentence_case(label: &str) -> String {
    let mut chars = label.chars();
    chars.next().map_or_else(String::new, |first| {
        first
            .to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect()
    })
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

    #[test]
    fn labels_come_in_sentence_case() {
        assert_eq!(sentence_case("CLOSE"), "Close");
        assert_eq!(sentence_case("ATRÁS"), "Atrás");
        assert_eq!(sentence_case(""), "");
    }
}
