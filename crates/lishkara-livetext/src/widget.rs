// SPDX-License-Identifier: GPL-3.0-or-later
//! The Live Text widget: an image you can select text on.
//!
//! - Pointer over the image: the words are faintly tinted, so you can see
//!   where the text is, and the pointer becomes a text cursor over words.
//! - Press on a word and drag: the words in between are selected (accent
//!   color). Press outside text: the selection is cleared.
//!
//! The app owns the selection; the widget reports changes through
//! `on_select`.

use cosmic::iced::advanced::layout::{self, Layout};
use cosmic::iced::advanced::renderer::{self, Quad, Renderer as _};
use cosmic::iced::advanced::widget::{self, Tree, tree};
use cosmic::iced::advanced::{Clipboard, Shell, image as adv_image};
use cosmic::iced::{
    Background, Border, Color, Element, Event, Length, Point, Rectangle, Size, mouse,
};
use cosmic::widget::image;

use crate::{Selection, Word, nearest_word, range, word_at};

/// Images are fitted to the space but never enlarged more than this.
const MAX_SCALE: f32 = 2.0;

pub struct LiveText<'a, Message> {
    handle: image::Handle,
    size: (u32, u32),
    words: &'a [Word],
    selection: Option<Selection>,
    on_select: Box<dyn Fn(Option<Selection>) -> Message + 'a>,
    width: Length,
    height: Length,
}

/// An image of `size` (pixels) with its recognized `words`.
pub fn live_text<'a, Message>(
    handle: image::Handle,
    size: (u32, u32),
    words: &'a [Word],
    selection: Option<Selection>,
    on_select: impl Fn(Option<Selection>) -> Message + 'a,
) -> LiveText<'a, Message> {
    LiveText {
        handle,
        size,
        words,
        selection,
        on_select: Box::new(on_select),
        width: Length::Fill,
        height: Length::Fill,
    }
}

impl<Message> LiveText<'_, Message> {
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Where the image is drawn inside `bounds`, and its scale.
    fn placement(&self, bounds: Rectangle) -> (Rectangle, f32) {
        let (iw, ih) = (self.size.0.max(1) as f32, self.size.1.max(1) as f32);
        let scale = (bounds.width / iw).min(bounds.height / ih).min(MAX_SCALE);
        let (w, h) = (iw * scale, ih * scale);
        let rect = Rectangle {
            x: bounds.x + (bounds.width - w) / 2.0,
            y: bounds.y + (bounds.height - h) / 2.0,
            width: w,
            height: h,
        };
        (rect, scale)
    }

    /// A screen point in image pixels.
    fn to_image(&self, bounds: Rectangle, p: Point) -> (f32, f32) {
        let (rect, scale) = self.placement(bounds);
        ((p.x - rect.x) / scale, (p.y - rect.y) / scale)
    }

    /// A word's box on screen.
    fn word_rect(&self, bounds: Rectangle, w: &Word) -> Rectangle {
        let (rect, scale) = self.placement(bounds);
        // A little padding so highlights don't touch the letters.
        let pad = (w.h * 0.12).max(1.0) * scale;
        Rectangle {
            x: rect.x + w.x * scale - pad,
            y: rect.y + w.y * scale - pad,
            width: w.w * scale + 2.0 * pad,
            height: w.h * scale + 2.0 * pad,
        }
    }
}

#[derive(Default)]
struct State {
    /// The word where the current drag started.
    anchor: Option<usize>,
    /// The last selection reported, to avoid repeating it.
    reported: Option<Selection>,
}

impl<Message> widget::Widget<Message, cosmic::Theme, cosmic::Renderer> for LiveText<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &cosmic::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let natural = Size::new(self.size.0 as f32, self.size.1 as f32);
        layout::Node::new(limits.resolve(self.width, self.height, natural))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut cosmic::Renderer,
        theme: &cosmic::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let (rect, _) = self.placement(bounds);
        adv_image::Renderer::draw_image(
            renderer,
            adv_image::Image {
                handle: self.handle.clone(),
                filter_method: adv_image::FilterMethod::Linear,
                rotation: cosmic::iced::Radians(0.0),
                border_radius: Default::default(),
                opacity: 1.0,
                snap: true,
            },
            rect,
            bounds,
        );

        let accent: Color = theme.cosmic().accent_color().into();
        let quad = |renderer: &mut cosmic::Renderer, r: Rectangle, alpha: f32| {
            renderer.fill_quad(
                Quad {
                    bounds: r,
                    border: Border {
                        radius: 3.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                Background::Color(Color { a: alpha, ..accent }),
            );
        };
        // Highlights go on a layer of their own: within one layer, images
        // are drawn after (over) quads, which would hide them.
        renderer.with_layer(bounds, |renderer| {
            // Show where the text is while the pointer is over the image.
            if cursor.is_over(rect) {
                for w in self.words {
                    quad(renderer, self.word_rect(bounds, w), 0.12);
                }
            }
            // One band per line, like a text selection, not a box per word.
            if let Some(sel) = self.selection {
                let (first, last) = range(sel);
                let mut band: Option<(u32, Rectangle)> = None;
                for w in self.words.iter().take(last + 1).skip(first) {
                    let r = self.word_rect(bounds, w);
                    band = match band {
                        Some((line, b)) if line == w.line => Some((line, b.union(&r))),
                        Some((_, b)) => {
                            quad(renderer, b, 0.40);
                            Some((w.line, r))
                        }
                        None => Some((w.line, r)),
                    };
                }
                if let Some((_, b)) = band {
                    quad(renderer, b, 0.40);
                }
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &cosmic::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let mut report = |state: &mut State, sel: Option<Selection>| {
            if state.reported != sel {
                state.reported = sel;
                shell.publish((self.on_select)(sel));
            }
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(p) = cursor.position_over(bounds) else {
                    return;
                };
                let hit = word_at(self.words, self.to_image(bounds, p));
                state.anchor = hit;
                report(state, hit.map(|i| (i, i)));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(anchor) = state.anchor
                    && let Some(i) = nearest_word(self.words, self.to_image(bounds, *position))
                {
                    report(state, Some((anchor, i)));
                }
                // The text tint follows the pointer.
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.anchor = None;
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &cosmic::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let on_text = cursor
            .position_over(bounds)
            .is_some_and(|p| word_at(self.words, self.to_image(bounds, p)).is_some());
        if on_text || state.anchor.is_some() {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, Message: 'a> From<LiveText<'a, Message>>
    for Element<'a, Message, cosmic::Theme, cosmic::Renderer>
{
    fn from(w: LiveText<'a, Message>) -> Self {
        Element::new(w)
    }
}
