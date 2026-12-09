use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use file_icons::FileIcons;
use gpui::{
    AnyElement, App, Bounds, Context, CursorStyle, DispatchPhase, Element, ElementId, Entity,
    EventEmitter, FocusHandle, Focusable, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, ParentElement,
    ParsedSvg, PinchEvent, Pixels, Point, Render, RenderImage, ScrollDelta, ScrollEvent, Size,
    Style, Styled, StyledImage, Subscription, Task, WeakEntity, Window, div, img, point, px, size,
};
use image_viewer::{FitToView, ResetZoom, ZoomIn, ZoomOut, ZoomToActualSize};
use language::{Buffer, BufferEvent};
use multi_buffer::MultiBuffer;
use project::ProjectPath;
use ui::{Tooltip, prelude::*};
use util::ResultExt as _;
use workspace::item::Item;
use workspace::notifications::NotifyResultExt;
use workspace::{Pane, Workspace};

use crate::{OpenFollowingPreview, OpenPreview, OpenPreviewToTheSide};

/// SVGs are vectors, so allow a much wider zoom range than the raster image viewer.
const MIN_ZOOM: f32 = 0.01;
const MAX_ZOOM: f32 = 64.0;
const ZOOM_STEP: f32 = 1.1;
/// Pixels per line for line-based (mouse wheel) scroll deltas.
const SCROLL_LINE_MULTIPLIER: f32 = 20.0;
/// The whole-image base layer is rasterized just sharp enough for the fitted view, and never
/// more than this many device pixels on its longest side. Anything sharper comes from the
/// viewport-sized detail layer.
const BASE_LAYER_MAX_SIZE: f32 = 2048.0;
/// Extra area rendered around the visible region of the detail layer, as a fraction of the
/// visible size on each side, so small pans don't need a re-render.
const DETAIL_LAYER_MARGIN: f32 = 0.25;
/// The largest detail layer, in device pixels per side (the renderer's own limit).
const DETAIL_LAYER_MAX_SIZE: f32 = 8192.0;
/// While zooming or panning, wait this long for input to settle before re-rendering detail.
const DETAIL_LAYER_DEBOUNCE: Duration = Duration::from_millis(80);

pub struct SvgPreviewView {
    focus_handle: FocusHandle,
    buffer: Option<Entity<Buffer>>,
    document: Option<Result<SvgDocument, SharedString>>,
    document_generation: usize,
    /// The whole image at modest resolution, so there is always something to show.
    base_layer: Option<RenderedLayer>,
    base_layer_request: Option<LayerRequest>,
    /// Only the visible region, at the current zoom's full resolution.
    detail_layer: Option<RenderedLayer>,
    detail_layer_request: Option<LayerRequest>,
    zoom_level: f32,
    pan_offset: Point<Pixels>,
    /// Set while dragging to pan.
    last_mouse_position: Option<Point<Pixels>>,
    container_bounds: Option<Bounds<Pixels>>,
    needs_initial_fit: bool,
    _parse_task: Task<()>,
    _base_layer_task: Task<()>,
    _detail_layer_task: Task<()>,
    _buffer_subscription: Option<Subscription>,
    _workspace_subscription: Option<Subscription>,
}

struct SvgDocument {
    parsed: Arc<ParsedSvg>,
    natural_size: Size<f32>,
    generation: usize,
}

/// A region of the SVG (in SVG user units) rasterized at `scale` device pixels per unit.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LayerRequest {
    generation: usize,
    region: Bounds<f32>,
    scale: f32,
}

impl LayerRequest {
    fn covers(&self, generation: usize, region: &Bounds<f32>, scale: f32) -> bool {
        const EPSILON: f32 = 0.01;
        self.generation == generation
            && (self.scale - scale).abs() <= scale * 0.001
            && self.region.origin.x <= region.origin.x + EPSILON
            && self.region.origin.y <= region.origin.y + EPSILON
            && self.region.origin.x + self.region.size.width
                >= region.origin.x + region.size.width - EPSILON
            && self.region.origin.y + self.region.size.height
                >= region.origin.y + region.size.height - EPSILON
    }
}

struct RenderedLayer {
    image: Arc<RenderImage>,
    request: LayerRequest,
}

#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Base,
    Detail,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SvgPreviewMode {
    /// The preview will always show the contents of the provided editor.
    Default,
    /// The preview will "follow" the last active editor of an SVG file.
    Follow,
}

impl SvgPreviewView {
    pub fn new(
        mode: SvgPreviewMode,
        active_buffer: Entity<MultiBuffer>,
        workspace_handle: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let workspace_subscription = if mode == SvgPreviewMode::Follow
                && let Some(workspace) = workspace_handle.upgrade()
            {
                Some(Self::subscribe_to_workspace(workspace, window, cx))
            } else {
                None
            };

            let buffer = active_buffer.read_with(cx, |buffer, _cx| buffer.as_singleton());

            let subscription = buffer
                .as_ref()
                .map(|buffer| Self::create_buffer_subscription(buffer, window, cx));

            cx.on_release_in(window, |this: &mut Self, window, _cx| {
                this.clear_layers(window);
            })
            .detach();

            let mut this = Self {
                focus_handle: cx.focus_handle(),
                buffer,
                document: None,
                document_generation: 0,
                base_layer: None,
                base_layer_request: None,
                detail_layer: None,
                detail_layer_request: None,
                zoom_level: 1.0,
                pan_offset: Point::default(),
                last_mouse_position: None,
                container_bounds: None,
                needs_initial_fit: true,
                _parse_task: Task::ready(()),
                _base_layer_task: Task::ready(()),
                _detail_layer_task: Task::ready(()),
                _buffer_subscription: subscription,
                _workspace_subscription: workspace_subscription,
            };
            this.parse_document(window, cx);

            this
        })
    }

    fn subscribe_to_workspace(
        workspace: Entity<Workspace>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(
            &workspace,
            window,
            move |this: &mut SvgPreviewView, workspace, event: &workspace::Event, window, cx| {
                if let workspace::Event::ActiveItemChanged = event {
                    let workspace = workspace.read(cx);
                    if let Some(active_item) = workspace.active_item(cx)
                        && let Some(buffer) = active_item.downcast::<MultiBuffer>()
                        && Self::is_svg_file(&buffer, cx)
                    {
                        let Some(buffer) = buffer.read(cx).as_singleton() else {
                            return;
                        };
                        if this.buffer.as_ref() != Some(&buffer) {
                            this._buffer_subscription =
                                Some(Self::create_buffer_subscription(&buffer, window, cx));
                            this.buffer = Some(buffer);
                            this.needs_initial_fit = true;
                            this.parse_document(window, cx);
                            cx.notify();
                        }
                    } else {
                        this.document = None;
                        this.clear_layers(window);
                        cx.notify();
                    }
                }
            },
        )
    }

    /// Parses the buffer's SVG in the background. Rasterizing happens later, per layer, once the
    /// view knows its size and zoom. The previous layers stay on screen until replaced, so
    /// editing the SVG doesn't flicker.
    fn parse_document(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(buffer) = self.buffer.as_ref() else {
            return;
        };

        let renderer = cx.svg_renderer();
        let content = buffer.read(cx).snapshot();
        let background_task =
            cx.background_spawn(async move { renderer.parse_svg(content.text().as_bytes()) });

        self._parse_task = cx.spawn_in(window, async move |this, cx| {
            let result = background_task.await;

            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(parsed) => {
                        view.document_generation += 1;
                        view.document = Some(Ok(SvgDocument {
                            natural_size: parsed.size(),
                            parsed: Arc::new(parsed),
                            generation: view.document_generation,
                        }));
                    }
                    Err(error) => {
                        view.document = Some(Err(error.to_string().into()));
                        view.clear_layers(window);
                    }
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn clear_layers(&mut self, window: &mut Window) {
        for layer in [self.base_layer.take(), self.detail_layer.take()]
            .into_iter()
            .flatten()
        {
            window.drop_image(layer.image).log_err();
        }
        self.base_layer_request = None;
        self.detail_layer_request = None;
    }

    /// Rasterizes `request` in the background and swaps it in when done. A newer request for
    /// the same layer replaces (and cancels) an older one that hasn't finished.
    fn request_layer(
        &mut self,
        layer: Layer,
        request: LayerRequest,
        parsed: Arc<ParsedSvg>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let renderer = cx.svg_renderer();
        let executor = cx.background_executor().clone();
        let debounce = layer == Layer::Detail && self.detail_layer.is_some();

        let task = cx.spawn_in(window, async move |this, cx| {
            if debounce {
                executor.timer(DETAIL_LAYER_DEBOUNCE).await;
            }
            let result = executor
                .spawn(async move {
                    renderer.render_parsed_region(&parsed, request.region, request.scale)
                })
                .await;

            this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(image) => {
                        let slot = match layer {
                            Layer::Base => &mut view.base_layer,
                            Layer::Detail => &mut view.detail_layer,
                        };
                        if let Some(previous) = slot.replace(RenderedLayer { image, request }) {
                            window.drop_image(previous.image).log_err();
                        }
                    }
                    // Keep the request recorded so a failing render isn't retried every frame.
                    Err(error) => log::warn!("failed to render SVG preview: {error}"),
                }
                cx.notify();
            })
            .ok();
        });

        match layer {
            Layer::Base => {
                self.base_layer_request = Some(request);
                self._base_layer_task = task;
            }
            Layer::Detail => {
                self.detail_layer_request = Some(request);
                self._detail_layer_task = task;
            }
        }
    }

    fn fit_to_view_zoom(container_size: Size<Pixels>, natural_size: Size<f32>) -> Option<f32> {
        let container_width: f32 = container_size.width.into();
        let container_height: f32 = container_size.height.into();
        if natural_size.width <= 0.0 || natural_size.height <= 0.0 {
            return None;
        }
        let zoom =
            (container_width / natural_size.width).min(container_height / natural_size.height);
        Some(zoom.clamp(MIN_ZOOM, MAX_ZOOM))
    }

    fn natural_size(&self) -> Option<Size<f32>> {
        match self.document.as_ref() {
            Some(Ok(document)) => Some(document.natural_size),
            _ => None,
        }
    }

    fn set_zoom(
        &mut self,
        new_zoom: f32,
        zoom_center: Option<Point<Pixels>>,
        cx: &mut Context<Self>,
    ) {
        let old_zoom = self.zoom_level;
        self.zoom_level = new_zoom.clamp(MIN_ZOOM, MAX_ZOOM);

        // Keep the point under `zoom_center` (a window position) fixed on screen.
        if let Some((center, bounds)) = zoom_center.zip(self.container_bounds) {
            let relative_center = point(
                center.x - bounds.origin.x - bounds.size.width / 2.0,
                center.y - bounds.origin.y - bounds.size.height / 2.0,
            );
            let offset_from_image_center = relative_center - self.pan_offset;
            let zoom_ratio = self.zoom_level / old_zoom;
            self.pan_offset += offset_from_image_center * (1.0 - zoom_ratio);
        }

        cx.notify();
    }

    fn zoom_in(&mut self, _: &ZoomIn, _window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom_level * ZOOM_STEP, None, cx);
    }

    fn zoom_out(&mut self, _: &ZoomOut, _window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(self.zoom_level / ZOOM_STEP, None, cx);
    }

    fn reset_zoom(&mut self, _: &ResetZoom, _window: &mut Window, cx: &mut Context<Self>) {
        self.zoom_level = 1.0;
        self.pan_offset = Point::default();
        cx.notify();
    }

    fn zoom_to_actual_size(
        &mut self,
        _: &ZoomToActualSize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reset_zoom(&ResetZoom, window, cx);
    }

    /// Fits the whole SVG to the pane. Unlike the initial view, this scales small SVGs up.
    fn fit_to_view(&mut self, _: &FitToView, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(zoom) = self
            .container_bounds
            .zip(self.natural_size())
            .and_then(|(bounds, natural_size)| Self::fit_to_view_zoom(bounds.size, natural_size))
        {
            self.zoom_level = zoom;
            self.pan_offset = Point::default();
            cx.notify();
        }
    }

    fn is_dragging(&self) -> bool {
        self.last_mouse_position.is_some()
    }

    /// Ctrl/Cmd + wheel zooms around the cursor; a plain wheel or trackpad scroll pans.
    fn handle_scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.modifiers.control || event.modifiers.platform {
            let delta: f32 = match event.delta {
                ScrollDelta::Pixels(pixels) => pixels.y.into(),
                ScrollDelta::Lines(lines) => lines.y * SCROLL_LINE_MULTIPLIER,
            };
            let zoom_factor = if delta > 0.0 {
                1.0 + delta.abs() * 0.01
            } else {
                1.0 / (1.0 + delta.abs() * 0.01)
            };
            self.set_zoom(self.zoom_level * zoom_factor, Some(event.position), cx);
        } else {
            let delta = match event.delta {
                ScrollDelta::Pixels(pixels) => pixels,
                ScrollDelta::Lines(lines) => lines.map(|line| px(line * SCROLL_LINE_MULTIPLIER)),
            };
            self.pan_offset += delta;
            cx.notify();
        }
    }

    fn handle_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.last_mouse_position = Some(event.position);
        cx.notify();
    }

    fn handle_mouse_up(
        &mut self,
        _event: &MouseUpEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.last_mouse_position = None;
        cx.notify();
    }

    fn handle_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(last_position) = self.last_mouse_position {
            self.pan_offset += event.position - last_position;
            self.last_mouse_position = Some(event.position);
            cx.notify();
        }
    }

    fn handle_pinch(&mut self, event: &PinchEvent, _window: &mut Window, cx: &mut Context<Self>) {
        self.set_zoom(
            self.zoom_level * (1.0 + event.delta),
            Some(event.position),
            cx,
        );
    }

    pub fn open_for_project_path(
        project_path: ProjectPath,
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let open_buffer = workspace
            .project()
            .update(cx, |project, cx| project.open_buffer(project_path, cx));

        cx.spawn_in(window, async move |workspace, cx| {
            let Some(buffer) = open_buffer
                .await
                .notify_workspace_async_err(workspace.clone(), cx)
            else {
                return;
            };

            workspace
                .update_in(cx, |workspace, window, cx| {
                    let buffer = cx.new(|cx| MultiBuffer::singleton(buffer, cx));
                    let pane = workspace.active_pane().clone();
                    Self::open_preview_in_pane(workspace, buffer, pane, window, cx);
                })
                .ok();
        })
        .detach();
    }

    fn find_existing_preview_item_idx(
        pane: &Pane,
        buffer: &Entity<MultiBuffer>,
        cx: &App,
    ) -> Option<usize> {
        let buffer_id = buffer.read(cx).as_singleton()?.entity_id();
        pane.items_of_type::<SvgPreviewView>()
            .find(|view| {
                view.read(cx)
                    .buffer
                    .as_ref()
                    .is_some_and(|buffer| buffer.entity_id() == buffer_id)
            })
            .and_then(|view| pane.index_for_item(&view))
    }

    pub fn resolve_active_item_as_svg_buffer(
        workspace: &Workspace,
        cx: &mut Context<Workspace>,
    ) -> Option<Entity<MultiBuffer>> {
        workspace
            .active_item(cx)?
            .act_as::<MultiBuffer>(cx)
            .filter(|buffer| Self::is_svg_file(&buffer, cx))
    }

    fn create_svg_view(
        mode: SvgPreviewMode,
        workspace: &mut Workspace,
        buffer: Entity<MultiBuffer>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Entity<SvgPreviewView> {
        let workspace_handle = workspace.weak_handle();
        SvgPreviewView::new(mode, buffer, workspace_handle, window, cx)
    }

    fn create_buffer_subscription(
        buffer: &Entity<Buffer>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(
            buffer,
            window,
            move |this, _buffer, event: &BufferEvent, window, cx| match event {
                BufferEvent::Edited { .. } | BufferEvent::Saved => {
                    this.parse_document(window, cx);
                }
                _ => {}
            },
        )
    }

    pub fn is_svg_path(path: &Path) -> bool {
        path.extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
    }

    pub fn is_svg_file(buffer: &Entity<MultiBuffer>, cx: &App) -> bool {
        buffer
            .read(cx)
            .as_singleton()
            .and_then(|buffer| buffer.read(cx).file())
            .is_some_and(|file| Self::is_svg_path(Path::new(file.file_name(cx))))
    }

    pub fn open_preview_in_pane(
        workspace: &mut Workspace,
        buffer: Entity<MultiBuffer>,
        pane: Entity<Pane>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        Self::activate_or_add_preview(workspace, buffer, pane, true, window, cx);
    }

    pub fn open_preview_to_the_side_of_pane(
        workspace: &mut Workspace,
        buffer: Entity<MultiBuffer>,
        origin_pane: Entity<Pane>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let target_pane = workspace.adjacent_pane_of(&origin_pane, window, cx);
        Self::activate_or_add_preview(workspace, buffer, target_pane, false, window, cx);
    }

    fn activate_or_add_preview(
        workspace: &mut Workspace,
        buffer: Entity<MultiBuffer>,
        pane: Entity<Pane>,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let existing_view_idx = Self::find_existing_preview_item_idx(pane.read(cx), &buffer, cx);
        if let Some(existing_view_idx) = existing_view_idx {
            pane.update(cx, |pane, cx| {
                pane.activate_item(existing_view_idx, focus, focus, window, cx);
            });
        } else {
            let view =
                Self::create_svg_view(SvgPreviewMode::Default, workspace, buffer, window, cx);
            pane.update(cx, |pane, cx| {
                pane.add_item(Box::new(view), focus, focus, None, window, cx)
            });
        }
        cx.notify();
    }

    pub fn register(workspace: &mut Workspace, _window: &mut Window, _cx: &mut Context<Workspace>) {
        workspace.register_action(move |workspace, _: &OpenPreview, window, cx| {
            if let Some(item) = workspace.item_for_action(window, cx)
                && let Some(buffer) = item.act_as::<MultiBuffer>(cx)
                && Self::is_svg_file(&buffer, cx)
                && let Some(pane) = workspace.pane_for_item_id(item.item_id())
            {
                Self::open_preview_in_pane(workspace, buffer, pane, window, cx);
            }
        });

        workspace.register_action(move |workspace, _: &OpenPreviewToTheSide, window, cx| {
            if let Some(buffer) = Self::resolve_active_item_as_svg_buffer(workspace, cx) {
                let pane = workspace.active_pane().clone();
                Self::open_preview_to_the_side_of_pane(workspace, buffer, pane, window, cx);
            }
        });

        workspace.register_action(move |workspace, _: &OpenFollowingPreview, window, cx| {
            if let Some(editor) = Self::resolve_active_item_as_svg_buffer(workspace, cx)
                && Self::is_svg_file(&editor, cx)
            {
                let view =
                    Self::create_svg_view(SvgPreviewMode::Follow, workspace, editor, window, cx);
                workspace.active_pane().update(cx, |pane, cx| {
                    pane.add_item(Box::new(view), true, true, None, window, cx)
                });
                cx.notify();
            }
        });
    }
}

/// Lays out the SVG at the view's zoom and pan, and requests the raster layers it needs.
struct SvgContentElement {
    view: Entity<SvgPreviewView>,
}

/// Where a rendered layer goes, relative to the element's origin.
struct PlacedLayer {
    image: Arc<RenderImage>,
    bounds: Bounds<Pixels>,
}

impl SvgPreviewView {
    /// Computes the layers to draw for `bounds` and requests any that are missing or stale.
    fn layout_layers(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<PlacedLayer> {
        self.container_bounds = Some(bounds);
        let Some(Ok(document)) = self.document.as_ref() else {
            return Vec::new();
        };
        let natural_size = document.natural_size;
        let generation = document.generation;
        let parsed = document.parsed.clone();

        if self.needs_initial_fit {
            // Like the image viewer: fit large SVGs, show small ones at their natural size.
            self.zoom_level =
                Self::fit_to_view_zoom(bounds.size, natural_size).map_or(1.0, |zoom| zoom.min(1.0));
            self.pan_offset = Point::default();
            self.needs_initial_fit = false;
        }

        let zoom = self.zoom_level;
        let window_scale = window.scale_factor();
        let container_width: f32 = bounds.size.width.into();
        let container_height: f32 = bounds.size.height.into();
        let pan_x: f32 = self.pan_offset.x.into();
        let pan_y: f32 = self.pan_offset.y.into();
        // The image's top-left corner, relative to the container, in logical pixels.
        let image_left = container_width / 2.0 - natural_size.width * zoom / 2.0 + pan_x;
        let image_top = container_height / 2.0 - natural_size.height * zoom / 2.0 + pan_y;

        let longest_side = natural_size.width.max(natural_size.height);
        if longest_side <= 0.0 {
            return Vec::new();
        }
        // Rendered once per parse; zooming never re-renders it. Sizing it to the pane rather than
        // to the maximum matters for SVGs with filters, masks or patterns, whose cost grows with
        // the pixel count.
        let base_is_current = self
            .base_layer_request
            .is_some_and(|request| request.generation == generation);
        if !base_is_current {
            let base_request = snap_request(LayerRequest {
                generation,
                region: Bounds {
                    origin: point(0.0, 0.0),
                    size: natural_size,
                },
                scale: Self::fit_to_view_zoom(bounds.size, natural_size)
                    .map_or(1.0, |fit_zoom| fit_zoom * window_scale)
                    .min(BASE_LAYER_MAX_SIZE / longest_side),
            });
            self.request_layer(Layer::Base, base_request, parsed.clone(), window, cx);
        }

        // The detail layer is only needed once the base layer would be visibly upscaled.
        let detail_scale = zoom * window_scale;
        let mut show_detail = false;
        if let Some(base_layer) = self.base_layer.as_ref()
            && detail_scale > base_layer.request.scale * 1.05
        {
            show_detail = true;
            let visible_left = (-image_left / zoom).max(0.0);
            let visible_top = (-image_top / zoom).max(0.0);
            let visible_right = ((container_width - image_left) / zoom).min(natural_size.width);
            let visible_bottom = ((container_height - image_top) / zoom).min(natural_size.height);
            if visible_right > visible_left && visible_bottom > visible_top {
                let visible = Bounds {
                    origin: point(visible_left, visible_top),
                    size: size(visible_right - visible_left, visible_bottom - visible_top),
                };
                let is_covered = [
                    self.detail_layer.as_ref().map(|layer| layer.request),
                    self.detail_layer_request,
                ]
                .into_iter()
                .flatten()
                .any(|request| request.covers(generation, &visible, detail_scale));
                if !is_covered {
                    let request = detail_request(generation, visible, natural_size, detail_scale);
                    self.request_layer(Layer::Detail, request, parsed, window, cx);
                }
            }
        }

        let place = |layer: &RenderedLayer| {
            let region = layer.request.region;
            PlacedLayer {
                image: layer.image.clone(),
                bounds: Bounds {
                    origin: point(
                        px(image_left + region.origin.x * zoom),
                        px(image_top + region.origin.y * zoom),
                    ),
                    size: size(px(region.size.width * zoom), px(region.size.height * zoom)),
                },
            }
        };
        let mut layers: Vec<PlacedLayer> = self.base_layer.iter().map(&place).collect();
        if show_detail {
            layers.extend(self.detail_layer.iter().map(&place));
        }
        layers
    }
}

/// Grows `request.region` so it maps to a whole number of device pixels, so the rendered
/// image lines up exactly with the region it's drawn over.
fn snap_request(mut request: LayerRequest) -> LayerRequest {
    let scale = request.scale;
    request.region.size.width = (request.region.size.width * scale).ceil() / scale;
    request.region.size.height = (request.region.size.height * scale).ceil() / scale;
    request
}

/// The visible region plus a margin, clamped to the image and to the renderer's size limit.
fn detail_request(
    generation: usize,
    visible: Bounds<f32>,
    natural_size: Size<f32>,
    scale: f32,
) -> LayerRequest {
    let margin_x = visible.size.width * DETAIL_LAYER_MARGIN;
    let margin_y = visible.size.height * DETAIL_LAYER_MARGIN;
    let left = (visible.origin.x - margin_x).max(0.0);
    let top = (visible.origin.y - margin_y).max(0.0);
    let right = (visible.origin.x + visible.size.width + margin_x).min(natural_size.width);
    let bottom = (visible.origin.y + visible.size.height + margin_y).min(natural_size.height);
    let padded = Bounds {
        origin: point(left, top),
        size: size(right - left, bottom - top),
    };
    let max_side = DETAIL_LAYER_MAX_SIZE / scale - 1.0;
    let region = if padded.size.width <= max_side && padded.size.height <= max_side {
        padded
    } else {
        visible
    };
    snap_request(LayerRequest {
        generation,
        region,
        scale,
    })
}

impl Element for SvgContentElement {
    type RequestLayoutState = ();
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let style = Style {
            size: size(relative(1.).into(), relative(1.).into()),
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let layers = self
            .view
            .update(cx, |view, cx| view.layout_layers(bounds, window, cx));

        let mut content = div()
            .relative()
            .size_full()
            .children(layers.into_iter().map(|layer| {
                img(layer.image)
                    .object_fit(ObjectFit::Fill)
                    .absolute()
                    .left(layer.bounds.origin.x)
                    .top(layer.bounds.origin.y)
                    .w(layer.bounds.size.width)
                    .h(layer.bounds.size.height)
            }))
            .into_any_element();
        content.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
        Some(content)
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(mut content) = prepaint.take() else {
            return;
        };

        // End a drag even if the button is released outside the preview.
        if self.view.read(cx).is_dragging() {
            let view = self.view.downgrade();
            window.on_mouse_event(move |_event: &MouseUpEvent, phase, _window, cx| {
                if phase == DispatchPhase::Bubble
                    && let Some(view) = view.upgrade()
                {
                    view.update(cx, |view, cx| {
                        view.last_mouse_position = None;
                        cx.notify();
                    });
                }
            });
        }

        content.paint(window, cx);
    }
}

impl SvgPreviewView {
    fn render_zoom_controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let zoom_percentage = format!("{}%", (self.zoom_level * 100.0).round() as i32);
        h_flex()
            .id("svg-preview-zoom-controls")
            .occlude()
            .absolute()
            .bottom_2()
            .right_2()
            .p_0p5()
            .gap_0p5()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().colors().border)
            .bg(cx.theme().colors().elevated_surface_background)
            .child(
                IconButton::new("zoom-out", IconName::Dash)
                    .icon_size(IconSize::Small)
                    .tooltip(|_window, cx| Tooltip::for_action("Zoom Out", &ZoomOut, cx))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.zoom_out(&ZoomOut, window, cx)),
                    ),
            )
            .child(
                h_flex()
                    .id("zoom-label")
                    .px_1()
                    .min_w_10()
                    .justify_center()
                    .cursor_pointer()
                    .child(Label::new(zoom_percentage).size(LabelSize::Small))
                    .tooltip(|_window, cx| Tooltip::for_action("Reset Zoom", &ResetZoom, cx))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.reset_zoom(&ResetZoom, window, cx)),
                    ),
            )
            .child(
                IconButton::new("zoom-in", IconName::Plus)
                    .icon_size(IconSize::Small)
                    .tooltip(|_window, cx| Tooltip::for_action("Zoom In", &ZoomIn, cx))
                    .on_click(cx.listener(|this, _, window, cx| this.zoom_in(&ZoomIn, window, cx))),
            )
            .child(
                IconButton::new("fit-to-view", IconName::Maximize)
                    .icon_size(IconSize::Small)
                    .tooltip(|_window, cx| Tooltip::for_action("Fit to View", &FitToView, cx))
                    .on_click(
                        cx.listener(|this, _, window, cx| this.fit_to_view(&FitToView, window, cx)),
                    ),
            )
    }
}

impl Render for SvgPreviewView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = div()
            .id("SvgPreview")
            // "ImageViewer" picks up the image viewer's zoom key bindings without keymap edits.
            .key_context("SvgPreview ImageViewer")
            .track_focus(&self.focus_handle(cx))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::reset_zoom))
            .on_action(cx.listener(Self::fit_to_view))
            .on_action(cx.listener(Self::zoom_to_actual_size))
            .on_scroll(cx.listener(Self::handle_scroll_wheel))
            .on_pinch(cx.listener(Self::handle_pinch))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::handle_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::handle_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::handle_mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::handle_mouse_up))
            .on_mouse_move(cx.listener(Self::handle_mouse_move))
            .cursor(if self.is_dragging() {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(cx.theme().colors().editor_background);

        match self.document.as_ref() {
            Some(Ok(_)) => root
                .child(SvgContentElement { view: cx.entity() })
                .child(self.render_zoom_controls(cx)),
            Some(Err(error)) => root.child(
                h_flex()
                    .size_full()
                    .justify_center()
                    .p_4()
                    .gap_2()
                    .child(Icon::new(IconName::Warning))
                    .child(error.clone()),
            ),
            None => root.child(
                h_flex()
                    .size_full()
                    .justify_center()
                    .p_4()
                    .child("No SVG file selected"),
            ),
        }
    }
}

impl Focusable for SvgPreviewView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<()> for SvgPreviewView {}

impl Item for SvgPreviewView {
    type Event = ();

    fn tab_icon(&self, _window: &Window, cx: &App) -> Option<Icon> {
        self.buffer
            .as_ref()
            .and_then(|buffer| buffer.read(cx).file())
            .and_then(|file| FileIcons::get_icon(file.path().as_std_path(), cx))
            .map(Icon::from_path)
            .or_else(|| Some(Icon::new(IconName::Image)))
    }

    fn tab_content_text(&self, _detail: usize, cx: &App) -> SharedString {
        self.buffer
            .as_ref()
            .and_then(|svg_path| svg_path.read(cx).file())
            .map(|name| format!("Preview {}", name.file_name(cx)).into())
            .unwrap_or_else(|| "SVG Preview".into())
    }

    fn telemetry_event_text(&self) -> Option<&'static str> {
        Some("svg preview: open")
    }

    fn to_item_events(_event: &Self::Event, _f: &mut dyn FnMut(workspace::item::ItemEvent)) {}
}
