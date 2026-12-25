//! Space analysis (phase 1): one measured folder tree, drilled down with a
//! breadcrumb, with a per-row share bar.
//!
//! Deliberately not a treemap (see the benchmark plan): the list, the share bar
//! and the breadcrumb answer "what is eating this disk" without the canvas
//! cost, and they stay usable at the 1024px minimum width.
//!
//! Deletion goes through `AppStore::cleanup_paths` → `CleanupExecutor`, i.e. the
//! same per-volume recovery area as every other cleanup. The analysis page
//! never deletes anything itself, so "restorable" keeps its meaning here too.

use crate::app::state::AppStore;
use crate::i18n::I18n;
use crate::prelude::*;
use crate::theme::{colors, radius, space};
use crate::ui::SearchInput;
use clv_core::{
    AnalysisCoverage, AnalysisReport, AnalysisSnapshot, AnalysisViewMode, CleanupCategory, DirNode,
    ExcludeScope, FileNode, RiskLevel, RuleDescription, ScanItem, SpaceDelta, TechStack,
    TreemapRect, analyze_excluding, format_bytes, paths_for_scope, record_analysis, squarify,
};
use gpui_kit::component::dialog::{DialogButtonProps, DialogFooter};
use gpui_kit::component::input::InputState;
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{Icon, IconName};
use gpui_kit::{
    AnyElement, Bounds, ClickEvent, ClipboardItem, Hsla, MouseMoveEvent, Pixels, Point, ShapedLine,
    Subscription, TextAlign, TextRun, canvas, fill, point, size,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Row height comes from the shared control scale (`control::row_height`), so
/// the analysis list lines up with every other list page. It holds a 15px name
/// and a 13px meta line with a 4px gap plus 8px vertical padding per side.
fn analysis_row_height() -> gpui_kit::Pixels {
    crate::theme::control::row_height()
}

/// "+820 MB" / "-1.2 GB" / "0 B" for the space-change line.
fn signed_bytes(delta: i64) -> String {
    if delta == 0 {
        return format_bytes(0);
    }
    let sign = if delta > 0 { '+' } else { '-' };
    format!("{sign}{}", format_bytes(delta.unsigned_abs()))
}

/// Whether the page-level "since last time" line may render.
///
/// Two rules, both from the plan: the snapshot describes the whole analysis
/// root, so a drilled-in view hides the line rather than making it look local
/// (no substitute text either); and a zero difference has nothing to say — the
/// old line read "0 B vs earlier today", which is noise on a double click.
fn shows_space_delta(at_root: bool, delta: &SpaceDelta) -> bool {
    at_root && delta.total_delta != 0
}

/// How many folders the delete confirmation names before folding the rest into
/// "and N more". Four rows plus the summary line still fit above the dialog's
/// footer at the 1024px minimum width.
const CONFIRM_LIST_LIMIT: usize = 4;

/// 1px inset on every side of a treemap tile, so two adjacent fills are 2px
/// apart — the same visual weight as the hairline between list rows.
const TREEMAP_GAP: f32 = 1.;

/// Smallest tile side the layout may produce, in logical pixels. A 0-byte
/// folder, or one far below its parent's total, would otherwise collapse to
/// nothing and stop being clickable.
const TREEMAP_MIN_TILE: f32 = 12.;

/// Padding between a tile edge and its label; also the room a label needs on
/// every side before it is drawn at all.
const TREEMAP_LABEL_PAD: f32 = 6.;

/// Gap between a tile's name line and its size line.
const TREEMAP_LABEL_GAP: f32 = 2.;

/// Hover readout geometry: padding inside the panel, and how far its corner
/// sits from the pointer (down-right, flipped at the canvas edges).
const TREEMAP_TOOLTIP_PAD_X: f32 = 8.;
const TREEMAP_TOOLTIP_PAD_Y: f32 = 6.;
const TREEMAP_TOOLTIP_OFFSET_X: f32 = 14.;
const TREEMAP_TOOLTIP_OFFSET_Y: f32 = 18.;

/// How far the pointer may travel inside one block before the readout is moved
/// again. The panel then always sits within a step of the pointer, while a
/// sweep across the canvas costs one repaint per step instead of one per move.
const TREEMAP_TOOLTIP_FOLLOW: f32 = 32.;

/// Directory names can legally be 255 characters, and a shaped line cannot be
/// ellipsised afterwards. The readout caps the name by character count well
/// inside the canvas, with an explicit `…` rather than a glyph cut at the edge.
const TREEMAP_TOOLTIP_NAME_MAX: usize = 48;

/// A child as the graphic view needs it: identity, drill index and the two
/// label strings. Cloned once per render so the canvas closures can own it.
#[derive(Clone)]
struct TreemapItem {
    index: usize,
    /// Child index to append to the trail for a folder that has subfolders.
    /// `None` for a direct file and for a leaf folder.
    drill_index: Option<usize>,
    /// Full path, shared by the hover readout, context menu and mark toggle.
    path: PathBuf,
    name: SharedString,
    size_bytes: u64,
    size_label: SharedString,
    /// A direct file block, filled with the raised surface instead of the card
    /// fill so files and folders stay distinguishable in the graphic view.
    is_file: bool,
    /// In the delete batch: the block is stroked in the warning colour whether
    /// or not the pointer is over it.
    marked: bool,
}

/// A laid-out block plus the child index it drills into.
struct TreemapTile {
    index: usize,
    rect: TreemapRect,
    /// Painted with the accent tint: the folder has no measured bytes, so its
    /// block is the layout minimum rather than a proportion.
    zero: bool,
    is_file: bool,
    /// Part of the delete batch (see [`TreemapItem::marked`]).
    marked: bool,
}

/// A fully shaped label that provably fits its tile.
struct TreemapLabel {
    line: ShapedLine,
    origin: Point<Pixels>,
    line_height: Pixels,
}

#[derive(Default)]
struct TreemapPrepaint {
    labels: Vec<TreemapLabel>,
    /// Present only while a block is hovered and still on screen: the readout
    /// panel and its two shaped lines, positioned in canvas space.
    tooltip: Option<TreemapTooltip>,
}

/// A fully laid-out hover readout: the surface, then the two lines on it.
struct TreemapTooltip {
    panel: TreemapRect,
    name: TreemapLabel,
    size: TreemapLabel,
}

/// Cap a name for the readout without splitting a character.
fn tooltip_name(name: &str) -> String {
    if name.chars().count() <= TREEMAP_TOOLTIP_NAME_MAX {
        return name.to_string();
    }
    let mut capped: String = name.chars().take(TREEMAP_TOOLTIP_NAME_MAX).collect();
    capped.push('…');
    capped
}

/// Which block sits under a point in canvas space. Shared by the hover readout
/// and the click drill so both agree on what a pointer position means.
fn hit_tile(tiles: &[TreemapTile], local: Point<Pixels>) -> Option<usize> {
    tiles.iter().find_map(|tile| {
        let left = px(tile.rect.x);
        let top = px(tile.rect.y);
        let right = px(tile.rect.x + tile.rect.w);
        let bottom = px(tile.rect.y + tile.rect.h);
        (local.x >= left && local.x < right && local.y >= top && local.y < bottom)
            .then_some(tile.index)
    })
}

/// Pointer readout for one block: a block too small for its own label still has
/// to be identifiable, so hovering it names it and shows its size next to the
/// pointer. The readout follows the pointer in steps (`TREEMAP_TOOLTIP_FOLLOW`)
/// rather than on every mouse move, so sweeping the canvas does not repaint it
/// per pixel. Graphic-only — it never touches the list, the selection or the
/// trail.
#[derive(Clone)]
struct GraphicHover {
    /// Child index of the block under the pointer.
    index: usize,
    /// Already capped to `TREEMAP_TOOLTIP_NAME_MAX`, so prepaint never has to
    /// measure something wider than the canvas.
    name: SharedString,
    size_label: SharedString,
    /// Pointer position in canvas space (the same space as the click hit test),
    /// so the panel can stay next to the pointer and inside the canvas.
    local: Point<Pixels>,
}

/// Shape one line with the window's current font family, at an explicit weight
/// and colour. Used instead of a text element because the canvas paints its
/// own labels and must know the measured width before deciding to draw.
fn shape_tile_text(
    text: &SharedString,
    font_size: Pixels,
    weight: FontWeight,
    color: Hsla,
    window: &mut Window,
) -> ShapedLine {
    let mut font = window.text_style().font();
    font.weight = weight;
    let run = TextRun {
        len: text.len(),
        font,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.clone(), font_size, &[run], None)
}

/// How the current folder's children are ordered. Only two meaningful orders
/// exist for a space breakdown: biggest first (the default) and name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AnalysisSort {
    Size,
    Name,
}

impl AnalysisSort {
    fn label(self, i18n: &I18n) -> &'static str {
        match self {
            Self::Size => i18n.analysis_sort_size(),
            Self::Name => i18n.analysis_sort_name(),
        }
    }
}

/// One row of the list view: either a subfolder (drillable) or a direct file
/// (leaf). Files live in the same list as folders so opening a folder shows
/// what is actually inside it instead of only its subfolders.
enum VisibleRow<'a> {
    Dir { index: usize, node: &'a DirNode },
    File { node: &'a FileNode },
}

impl<'a> VisibleRow<'a> {
    fn name(&self) -> &'a str {
        match self {
            Self::Dir { node, .. } => &node.name,
            Self::File { node } => &node.name,
        }
    }

    fn path(&self) -> &'a Path {
        match self {
            Self::Dir { node, .. } => &node.path,
            Self::File { node } => &node.path,
        }
    }

    fn size_bytes(&self) -> u64 {
        match self {
            Self::Dir { node, .. } => node.size_bytes,
            Self::File { node } => node.size_bytes,
        }
    }
}

/// A folder marked for deletion. The name and the size are captured when the
/// mark is placed: marks outlive the layer and the view mode they were placed
/// in, so the selection bar's total and the confirmation preview must not
/// depend on walking the tree again — the folder may no longer be on screen, or
/// the search may hide it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MarkedEntry {
    name: String,
    size_bytes: u64,
}

/// The delete batch, shared by the list and the graphic. Ordered by path so
/// the confirmation preview names the same folders in the same order on every
/// render.
#[derive(Default)]
struct Marks(BTreeMap<PathBuf, MarkedEntry>);

impl Marks {
    fn contains(&self, path: &Path) -> bool {
        self.0.contains_key(path)
    }

    /// Marking twice un-marks. The stored size is the one measured at the first
    /// mark, so an entry never changes identity halfway through a batch.
    fn toggle(&mut self, path: PathBuf, name: String, size_bytes: u64) {
        if self.0.remove(&path).is_none() {
            self.0.insert(path, MarkedEntry { name, size_bytes });
        }
    }

    fn insert(&mut self, path: PathBuf, name: String, size_bytes: u64) {
        self.0.insert(path, MarkedEntry { name, size_bytes });
    }

    fn remove(&mut self, path: &Path) {
        self.0.remove(path);
    }

    fn clear(&mut self) {
        self.0.clear();
    }

    /// Drop marks that a successful cleanup deleted, including marks nested
    /// under a removed parent folder. Marks for failed deletions stay so the
    /// user can retry them.
    fn retain_not_removed(&mut self, removed: &[PathBuf]) {
        self.0.retain(|path, _| {
            !removed
                .iter()
                .any(|target| clv_core::paths::is_under(path, target))
        });
    }

    fn len(&self) -> usize {
        self.0.len()
    }

    /// Everything marked: cross-layer, cross-view and including rows the search
    /// filter hides.
    fn total_bytes(&self) -> u64 {
        self.0.values().map(|marked| marked.size_bytes).sum()
    }

    fn iter(&self) -> impl Iterator<Item = (&PathBuf, &MarkedEntry)> {
        self.0.iter()
    }
}

pub struct AnalysisView {
    store: Entity<AppStore>,
    /// Last cleanup completion counter this view has applied, so the store
    /// observer only touches the tree when a cleanup actually finished.
    seen_cleanup_seq: u64,
    #[allow(dead_code)]
    _store_subscription: Subscription,
    report: Option<AnalysisReport>,
    scanning: bool,
    cancel: Option<Arc<AtomicBool>>,
    /// Child indices from the root to the folder on screen (`[]` = root).
    trail: Vec<usize>,
    /// Folders and files marked for a batch delete, keyed by absolute path. The
    /// set is deliberately independent of the trail and the view mode: marks
    /// placed in one folder stay marked while the user keeps browsing.
    marked: Marks,
    /// Row under the pointer in the list. The inline "open folder" button only
    /// shows on the hovered row (or on a marked one) while keeping its slot, so
    /// the size / share / arrow columns never move.
    hovered_row: Option<PathBuf>,
    error: Option<String>,
    /// Something was deleted since the measurement and could not be applied to
    /// the tree: the sizes are no longer verified. Shown as a banner until the
    /// next analysis.
    stale: bool,
    /// Case-insensitive substring over the current folder's child names. Only
    /// affects the on-screen list, never the breadcrumb or the selection.
    search_query: String,
    search_input: Option<SearchInput>,
    sort: AnalysisSort,
    /// Block under the pointer in the graphic view, with the readout text.
    /// `None` in the list, outside the canvas, over a gap, or right after a
    /// drill (the blocks under the pointer changed identity).
    graphic_hover: Option<GraphicHover>,
    /// Change against the previous analysis of the same root. `None` for the
    /// first run, after a cancelled run (its numbers are floors, comparing
    /// them would be noise), and while a new run is measuring.
    space_delta: Option<SpaceDelta>,
}

impl AnalysisView {
    pub fn new(store: Entity<AppStore>, cx: &mut Context<Self>) -> Self {
        let store_subscription = cx.observe(&store, |view, store, cx| {
            let (seq, removed) = {
                let store = store.read(cx);
                if store.cleanup_finished_seq == view.seen_cleanup_seq {
                    return;
                }
                (
                    store.cleanup_finished_seq,
                    store.last_cleanup_removed_paths.clone(),
                )
            };
            view.seen_cleanup_seq = seq;
            if view.apply_cleanup_removals(&removed) {
                cx.notify();
            }
        });
        let seen_cleanup_seq = store.read(cx).cleanup_finished_seq;
        Self {
            store,
            seen_cleanup_seq,
            _store_subscription: store_subscription,
            report: None,
            scanning: false,
            cancel: None,
            trail: Vec::new(),
            marked: Marks::default(),
            hovered_row: None,
            error: None,
            stale: false,
            search_query: String::new(),
            search_input: None,
            sort: AnalysisSort::Size,
            graphic_hover: None,
            space_delta: None,
        }
    }

    /// Reflect a finished cleanup in the measured tree without re-walking the
    /// disk: deleted folders/files leave the rows and every ancestor's size is
    /// reduced by the measured amount. Returns whether the view changed.
    fn apply_cleanup_removals(&mut self, removed: &[PathBuf]) -> bool {
        if removed.is_empty() {
            return false;
        }
        let Some(report) = self.report.as_mut() else {
            return false;
        };
        let current_path = report.node_at(&self.trail).map(|node| node.path.clone());
        let matched = report.remove_paths(removed);
        if matched == 0 {
            // The cleanup touched something outside this analysis tree.
            return false;
        }
        self.marked.retain_not_removed(removed);
        self.trail = current_path
            .and_then(|path| nearest_trail(report, &path))
            .unwrap_or_default();
        self.hovered_row = None;
        self.graphic_hover = None;
        self.space_delta = None;
        // If every removed path was accounted for, the remaining numbers are
        // consistent with the last measurement; only an unrepresented removal
        // (a hidden file, a path outside the tree) needs the stale banner.
        self.stale = matched < removed.len();
        true
    }

    fn ensure_search_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let i18n = self.store.read(cx).i18n();
        let placeholder = i18n.analysis_search_placeholder();
        let lang = i18n.lang;
        let initial = self.search_query.clone();
        ui::ensure_search_input(
            &mut self.search_input,
            placeholder,
            initial,
            lang,
            window,
            cx,
            move |view, value, cx| {
                view.search_query = value;
                cx.notify();
            },
        )
    }

    /// Subfolders and direct files of the folder on screen after the search
    /// filter and sort. Subfolders carry their original child index so drilling
    /// down still addresses the right `DirNode`.
    fn visible_rows<'a>(&self, node: &'a DirNode) -> Vec<VisibleRow<'a>> {
        let query = self.search_query.trim().to_lowercase();
        let mut rows: Vec<VisibleRow<'a>> = node
            .children
            .iter()
            .enumerate()
            .filter(|(_, child)| query.is_empty() || child.name.to_lowercase().contains(&query))
            .map(|(index, child)| VisibleRow::Dir { index, node: child })
            .chain(
                node.files
                    .iter()
                    .filter(|file| query.is_empty() || file.name.to_lowercase().contains(&query))
                    .map(|file| VisibleRow::File { node: file }),
            )
            .collect();
        match self.sort {
            AnalysisSort::Size => rows.sort_by(|a, b| {
                b.size_bytes()
                    .cmp(&a.size_bytes())
                    .then_with(|| a.name().to_lowercase().cmp(&b.name().to_lowercase()))
            }),
            AnalysisSort::Name => rows.sort_by(|a, b| {
                a.name()
                    .to_lowercase()
                    .cmp(&b.name().to_lowercase())
                    .then_with(|| b.size_bytes().cmp(&a.size_bytes()))
            }),
        }
        rows
    }

    fn start_analysis(&mut self, cx: &mut Context<Self>) {
        if self.scanning {
            return;
        }
        let i18n = self.store.read(cx).i18n();
        // Only exclusions that name the analysis scope: a path hidden from
        // cleanup or the large-file list must stay in the disk usage picture.
        let excludes = paths_for_scope(
            &self.store.read(cx).settings.exclude_paths,
            ExcludeScope::Analysis,
        );
        let Some(root) = clv_core::paths::user_home_dir() else {
            self.error = Some(i18n.analysis_empty_hint().into());
            cx.notify();
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        self.scanning = true;
        self.error = None;
        self.trail.clear();
        self.marked.clear();
        self.graphic_hover = None;
        self.space_delta = None;
        cx.notify();

        let cancel_for_task = cancel.clone();
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_spawn(
                    async move { analyze_excluding(&root, &cancel_for_task, &excludes) },
                )
                .await;
            weak.update(cx, |view, cx| {
                view.scanning = false;
                view.cancel = None;
                match result {
                    Ok(report) => {
                        // A cancelled walk measured only part of the tree. Its
                        // numbers are honest floors, so they are kept — but a
                        // pending "deleted since measurement" warning is still
                        // true and must not be cleared by a stopped run.
                        let cancelled = report.cancelled;
                        let scanned_at = report.scanned_at;
                        // Only a finished run is a valid baseline: a cancelled
                        // one measured part of the tree and would poison the
                        // next difference.
                        let snapshot = (!cancelled).then(|| AnalysisSnapshot::from_report(&report));
                        view.report = Some(report);
                        if !cancelled {
                            view.stale = false;
                        }
                        view.trail.clear();
                        view.marked.clear();
                        view.graphic_hover = None;
                        view.error = None;
                        view.space_delta = None;
                        if let Some(snapshot) = snapshot {
                            // Snapshot bookkeeping is file IO; keep it off the
                            // UI thread and let the line appear when it lands.
                            cx.spawn(async move |weak, cx| {
                                let delta = cx
                                    .background_spawn(async move { record_analysis(snapshot) })
                                    .await;
                                weak.update(cx, |view, cx| {
                                    // A newer run may have landed meanwhile.
                                    if view.report.as_ref().map(|report| report.scanned_at)
                                        == Some(scanned_at)
                                    {
                                        view.space_delta = delta;
                                        cx.notify();
                                    }
                                })
                                .ok();
                            })
                            .detach();
                        }
                    }
                    Err(error) => view.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Ask the running walk to stop. The core loop polls the flag at every
    /// directory and every entry, so this returns almost immediately even on a
    /// cold cache; the task reports `cancelled` when it unwinds.
    fn cancel_analysis(&mut self, cx: &mut Context<Self>) {
        if let Some(flag) = &self.cancel {
            flag.store(true, Ordering::Relaxed);
            cx.notify();
        }
    }

    /// The folder currently shown; `None` before the first analysis or after a
    /// delete invalidated the trail.
    fn current<'a>(&self, report: &'a AnalysisReport) -> Option<&'a DirNode> {
        report.node_at(&self.trail)
    }

    fn open_coverage_dialog(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        coverage: AnalysisCoverage,
    ) {
        let (i18n, elevated) = {
            let store = self.store.read(cx);
            (store.i18n(), store.elevated)
        };
        let store = self.store.clone();
        let mut reasons: Vec<String> = Vec::new();
        if coverage.permission_denied > 0 {
            reasons.push(i18n.analysis_omit_permission(coverage.permission_denied));
        }
        if coverage.read_errors > 0 {
            reasons.push(i18n.analysis_omit_read_errors(coverage.read_errors));
        }
        if coverage.links_or_mounts > 0 {
            reasons.push(i18n.analysis_omit_links(coverage.links_or_mounts));
        }
        if coverage.listings_truncated > 0 {
            reasons.push(i18n.analysis_omit_listings(coverage.listings_truncated));
        }
        if coverage.depth_truncated > 0 {
            reasons.push(i18n.analysis_omit_depth(coverage.depth_truncated));
        }
        if coverage.other > 0 {
            reasons.push(i18n.analysis_omit_other(coverage.other));
        }
        let budget_exceeded = coverage.budget_exceeded;
        let title = i18n.analysis_coverage_title();
        let intro = i18n.analysis_coverage_intro();
        let state = if elevated {
            i18n.analysis_elevated_state()
        } else {
            i18n.analysis_standard_state()
        };
        let show_relaunch = !elevated && coverage.permission_denied > 0;
        let relaunch_label = i18n.analysis_relaunch_elevated();
        let ok_text = i18n.dialog_ok();

        window.open_alert_dialog(cx, move |alert, _, _| {
            let mut body = v_flex()
                .gap(space::x2())
                .child(ui::body_text(intro))
                .children(reasons.iter().cloned().map(ui::meta_text))
                .when(budget_exceeded, |el| {
                    el.child(ui::meta_text(i18n.analysis_omit_budget()))
                })
                .child(
                    div()
                        .text_size(crate::theme::font_meta())
                        .text_color(colors::text_secondary())
                        .child(state),
                );
            if show_relaunch {
                let store = store.clone();
                body = body.child(
                    ui::inline_link("analysis-relaunch", relaunch_label).on_click(
                        move |_, _, cx| {
                            store.update(cx, |store, cx| store.request_elevation(cx));
                        },
                    ),
                );
            }
            alert
                .title(title)
                .child(body)
                .button_props(DialogButtonProps::default().ok_text(ok_text))
        });
    }
}

impl Render for AnalysisView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Build or refresh the search field before any long-lived borrow of the
        // report freezes `self`/`cx`.
        let search_input = self.ensure_search_input(window, cx);
        // Read the entity once and drop the borrow before any listener capture:
        // `cx.listener` needs `&mut Context`, which cannot coexist with a live
        // `Entity::read` borrow.
        let (i18n, view_mode) = {
            let store = self.store.read(cx);
            (store.i18n(), store.analysis_view)
        };
        // The graphic is the default for a session that never picked a view;
        // `graphic` only changes the body and the page-level controls that are
        // meaningless without rows.
        let graphic = view_mode == AnalysisViewMode::Graphic;
        let Some(report) = self.report.as_ref() else {
            return self.render_without_report(cx).into_any_element();
        };
        let Some(node) = self.current(report) else {
            // A delete can invalidate an index path; fall back to the root
            // instead of rendering a blank page.
            self.trail.clear();
            return self.render_without_report(cx).into_any_element();
        };
        let current = node.clone();
        let total = current.size_bytes;
        let coverage = report.coverage;
        // The on-screen rows (after search + sort): "select all" and the
        // per-row mark state read from this list, while the delete set is the
        // mark set itself — cross-layer and including rows the search hides.
        let visible = self.visible_rows(&current);
        let visible_count = visible.len();
        let query_active = !self.search_query.trim().is_empty();
        let marked_count = self.marked.len();
        let marked_total = self.marked.total_bytes();
        // "Select all" describes the rows on screen only: it never reaches
        // another layer, and a row the search hides is not ticked by it.
        let visible_marked = visible
            .iter()
            .filter(|row| self.marked.contains(row.path()))
            .count();
        let all_selected = visible_count > 0 && visible_marked == visible_count;
        let partial = current.partial || report.root.partial;
        let size_label = current.size_human();

        // Header: title + coverage chip + the single primary action.
        let mut header = h_flex()
            .items_center()
            .gap(space::x3())
            .child(ui::page_header(i18n.analysis_title(), None::<SharedString>));
        // Chip = "what did we fail to read", not "what did the caps limit":
        // truncation is a property of a bounded walk and the summary already
        // says the sizes are lower bounds. When nothing failed but the walk was
        // capped, the chip is the only way into the detail dialog, so it stays
        // with a neutral label and no number.
        let chip_label = if coverage.not_counted() > 0 {
            Some(i18n.analysis_coverage_chip(coverage.not_counted()))
        } else if coverage.has_truncation() {
            Some(i18n.analysis_coverage_details().to_string())
        } else {
            None
        };
        if let Some(label) = chip_label {
            let chip = ui::chip(label)
                .id("analysis-coverage")
                .cursor_pointer()
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.open_coverage_dialog(window, cx, coverage);
                }));
            header = header.child(chip);
        }
        // Page-level switch (list / graphic), not per-folder: it changes how
        // the same trail is drawn, and the choice is persisted in the session.
        // Fluent's own segmented track (`#f5f5f5`) sits only 2/255 away from the
        // page behind the header, so the track was invisible in light and the
        // two labels read as two more chips next to the coverage chip. A
        // hairline in the shared border token draws the track in both themes
        // without a new colour; the selected pill keeps the theme's tab colour.
        let mode_tabs = TabBar::new("analysis-view-mode")
            .flex_shrink_0()
            .segmented()
            .border_1()
            .border_color(colors::border())
            .selected_index(usize::from(graphic))
            .child(Tab::new().label(i18n.analysis_view_list()))
            .child(Tab::new().label(i18n.analysis_view_graphic()))
            .on_click(cx.listener(|view, index, window, cx| {
                let mode = if *index == 1 {
                    AnalysisViewMode::Graphic
                } else {
                    AnalysisViewMode::List
                };
                // The graphic draws every child of the folder, so a search
                // filter would silently stop applying — and a filter left in
                // the box would look active over a full treemap. Switching to
                // the graphic drops it; switching back therefore starts with an
                // empty search field.
                if mode == AnalysisViewMode::Graphic {
                    view.search_query.clear();
                    // Clear the widget too, not just the stored query: the
                    // field is hidden in the graphic view, so a stale string
                    // would come back with the list and no longer filter
                    // anything it claims to filter.
                    let input = view.ensure_search_input(window, cx);
                    input.update(cx, |state, cx| state.set_value("", window, cx));
                }
                view.graphic_hover = None;
                view.store.update(cx, |store, _| {
                    store.analysis_view = mode;
                    // Only a click here counts as a choice; the periodic
                    // snapshot writes the field for every session, so without
                    // this the old default would persist forever.
                    store.analysis_view_chosen = true;
                });
                cx.notify();
            }));
        header = header.child(mode_tabs);
        header = header.child(div().flex_1());
        if self.scanning {
            // A `loading` button in gpui-kit is as inert as a disabled one
            // (`Button::is_interactive`), so cancel must be a second, live
            // button rather than the same button re-labelled.
            header = header
                .child(
                    ui::action_button(
                        "analysis-run",
                        i18n.analysis_analyzing(),
                        Some(IconName::ChartPie),
                        true,
                        cx,
                    )
                    .loading(true),
                )
                .child(
                    ui::action_button("analysis-cancel", i18n.analysis_cancel(), None, false, cx)
                        .on_click(cx.listener(|view, _, _, cx| view.cancel_analysis(cx))),
                );
        } else {
            header = header.child(
                ui::action_button(
                    "analysis-run",
                    if self.stale {
                        i18n.analysis_rescan()
                    } else {
                        i18n.analysis_start()
                    },
                    Some(IconName::ChartPie),
                    true,
                    cx,
                )
                .on_click(cx.listener(|view, _, _, cx| view.start_analysis(cx))),
            );
        }

        // Breadcrumb: every ancestor stays one click away; the last segment is
        // the folder on screen and is not a link.
        let crumbs = report.ancestors(&self.trail);
        let mut crumb_row = h_flex().items_center().gap(space::x1()).flex_wrap();
        for (depth, ancestor) in crumbs.iter().enumerate() {
            if depth > 0 {
                crumb_row = crumb_row.child(
                    div()
                        .text_size(crate::theme::font_meta())
                        .text_color(colors::text_muted())
                        .child("›"),
                );
            }
            let label = if depth == 0 {
                i18n.analysis_home_root().to_string()
            } else {
                ancestor.name.clone()
            };
            if depth + 1 == crumbs.len() {
                crumb_row = crumb_row.child(
                    div()
                        .max_w(px(240.))
                        .truncate()
                        .text_size(crate::theme::font_body())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors::text_primary())
                        .child(label),
                );
            } else {
                let trail = self.trail[..depth].to_vec();
                crumb_row = crumb_row.child(
                    ui::text_action(SharedString::from(format!("analysis-crumb-{depth}")), label)
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.trail = trail.clone();
                            // Marks survive the move: they belong to the page's
                            // single delete batch, not to the folder they were
                            // placed in.
                            view.hovered_row = None;
                            // The blocks now describe another folder.
                            view.graphic_hover = None;
                            cx.notify();
                        })),
                );
            }
        }

        // Search + sort sit on the right of the breadcrumb row. Both only
        // reshape the current folder's list; neither touches the breadcrumb.
        let mut sort_row = h_flex().items_center().gap(space::x1()).flex_shrink_0();
        for sort in [AnalysisSort::Size, AnalysisSort::Name] {
            let active = self.sort == sort;
            let pill_id = match sort {
                AnalysisSort::Size => "analysis-sort-size",
                AnalysisSort::Name => "analysis-sort-name",
            };
            sort_row = sort_row.child(
                ui::ghost_pill(pill_id, sort.label(&i18n), active, cx).on_click(cx.listener(
                    move |view, _, _, cx| {
                        view.sort = sort;
                        cx.notify();
                    },
                )),
            );
        }
        // Search and sort only shape the list; the treemap always draws every
        // direct child, so the controls are hidden rather than silently inert.
        // "Open this folder" is the one visible way into the file manager: the
        // context menu still has it, but nothing advertised that.
        let open_current = {
            let target = ui::folder_open_target(&current.path);
            ui::sm_button(
                Button::new("analysis-open-current")
                    .icon(Icon::new(ui::ACTION_OPEN_FOLDER).with_size(px(16.)))
                    .label(i18n.analysis_open_folder())
                    .ghost(),
            )
            .flex_shrink_0()
            .on_click(move |_, _, _| {
                open::that(&target).ok();
            })
        };
        let mut crumb_bar = h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(space::x3())
            .child(div().flex_1().min_w_0().child(crumb_row));
        if !graphic {
            crumb_bar = crumb_bar.child(
                h_flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(space::x2())
                    .child(div().w(px(200.)).child(ui::search_field(&search_input)))
                    .child(sort_row)
                    .child(open_current),
            );
        } else {
            crumb_bar = crumb_bar.child(open_current);
        }

        let summary = i18n.analysis_summary(
            current.children.len() + current.hidden_children,
            current.direct_files,
            &size_label,
        );
        let mut sub = h_flex().items_center().gap(space::x3()).flex_wrap().child(
            div()
                .text_size(crate::theme::font_meta())
                .text_color(colors::text_muted())
                .child(summary),
        );
        if partial {
            // Two different reasons make a size a lower bound, and they must
            // not look alike: a failed read is a real gap (warning colour), a
            // capped walk is by design (muted). `partial` alone cannot tell
            // them apart, the report-wide coverage can.
            let unreadable = coverage.not_counted() > 0;
            sub = sub.child(
                div()
                    .text_size(crate::theme::font_meta())
                    .text_color(if unreadable {
                        colors::warn_orange()
                    } else {
                        colors::text_muted()
                    })
                    .child(if unreadable {
                        i18n.analysis_partial_hint()
                    } else {
                        i18n.analysis_partial_capped()
                    }),
            );
        }
        if current.hidden_children > 0 && !graphic {
            // In the graphic view the same cap is one line above the canvas, so
            // do not say it twice. The list keeps its own line.
            sub = sub.child(ui::meta_text(
                i18n.analysis_hidden_children(current.hidden_children),
            ));
        }
        if current.hidden_files > 0 && !graphic {
            sub = sub.child(ui::meta_text(
                i18n.analysis_hidden_files(current.hidden_files),
            ));
        }
        if report.cancelled {
            sub = sub.child(ui::meta_text(i18n.analysis_cancelled_notice()));
        }

        // Selection bar: one primary (destructive) action per page. The count
        // and the total describe the whole mark set, so they stay meaningful
        // after drilling into another folder (batch K).
        let mut toolbar = h_flex()
            .items_center()
            .justify_between()
            .gap(space::x2())
            .child(
                h_flex()
                    .items_center()
                    .gap(space::x2())
                    // "Select all" belongs to the list; the graphic marks one
                    // block at a time through the context menu.
                    .when(!graphic, |el| {
                        el.child(
                            ui::ghost_pill(
                                "analysis-select-all",
                                i18n.large_files_select_all(),
                                all_selected,
                                cx,
                            )
                            .on_click(cx.listener(|view, _, _, cx| {
                                // Operate only on the rows the search filter leaves
                                // visible, so "select all" can never tick a hidden
                                // folder or reach another layer.
                                let rows: Vec<(PathBuf, String, u64)> = match &view.report {
                                    Some(report) => match report.node_at(&view.trail) {
                                        Some(node) => view
                                            .visible_rows(node)
                                            .into_iter()
                                            .map(|row| {
                                                (
                                                    row.path().to_path_buf(),
                                                    row.name().to_string(),
                                                    row.size_bytes(),
                                                )
                                            })
                                            .collect(),
                                        None => return,
                                    },
                                    None => return,
                                };
                                let all_on = !rows.is_empty()
                                    && rows.iter().all(|(path, _, _)| view.marked.contains(path));
                                for (path, name, size_bytes) in rows {
                                    if all_on {
                                        view.marked.remove(&path);
                                    } else {
                                        view.marked.insert(path, name, size_bytes);
                                    }
                                }
                                cx.notify();
                            })),
                        )
                    })
                    .when(marked_count > 0, |el| {
                        el.child(
                            div()
                                .text_size(crate::theme::font_body())
                                .text_color(colors::text_secondary())
                                .child(
                                    i18n.analysis_selected(
                                        marked_count,
                                        &format_bytes(marked_total),
                                    ),
                                ),
                        )
                    }),
            );
        // Clearing never deletes; it only empties the batch.
        let clear_marks = ui::ghost_pill(
            "analysis-clear-marks",
            i18n.analysis_clear_marks(),
            false,
            cx,
        )
        .on_click(cx.listener(|view, _, _, cx| {
            view.marked.clear();
            cx.notify();
        }));
        let mut actions = h_flex()
            .flex_shrink_0()
            .items_center()
            .gap(space::x2())
            .when(marked_count > 0, |el| el.child(clear_marks));
        {
            // The delete set is everything marked: cross-layer, cross-view and
            // including rows the search hides, because the user marked each one
            // by hand. The stored name and size are used as-is — the batch must
            // not depend on the tree still resolving to the same folders.
            let items: Vec<ScanItem> = self
                .marked
                .iter()
                .map(|(path, marked)| marked_item(path, marked))
                .collect();
            let count = items.len();
            let body_text = i18n.analysis_confirm_body(
                count,
                &format_bytes(items.iter().map(|item| item.size_bytes).sum()),
                // Deletion here always goes to the recovery area, independent of
                // the global "permanent delete" preference — see
                // `AppStore::cleanup_paths_recoverable`.
                true,
            );
            // These are folders the user picked by hand, with no rule table to
            // vouch for them, so the dialog names what is about to go. Four
            // rows fit at the dialog's width; the rest is a count.
            let preview: Vec<(SharedString, SharedString)> = items
                .iter()
                .take(CONFIRM_LIST_LIMIT)
                .map(|item| {
                    (
                        item.name.clone().into(),
                        format_bytes(item.size_bytes).into(),
                    )
                })
                .collect();
            let more = count.saturating_sub(preview.len());
            actions = actions.child(
                ui::danger_cta("analysis-delete", i18n.analysis_delete_marked(), count > 0)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        if items.is_empty() {
                            return;
                        }
                        let items = items.clone();
                        let title = i18n.analysis_confirm_title();
                        let ok_text = i18n.analysis_confirm_delete();
                        let cancel_text = i18n.dialog_cancel();
                        let body_text = body_text.clone();
                        let preview = preview.clone();
                        let more_label = (more > 0).then(|| i18n.analysis_confirm_more(more));
                        let store = view.store.clone();
                        window.open_alert_dialog(cx, move |alert, _, _| {
                            let items = items.clone();
                            let store = store.clone();
                            let mut body = v_flex()
                                .gap(space::x2())
                                .child(div().child(body_text.clone()));
                            if !preview.is_empty() {
                                let mut list = v_flex().gap(space::x1());
                                for (name, size) in &preview {
                                    list = list.child(
                                        h_flex()
                                            .justify_between()
                                            .gap(space::x3())
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(crate::theme::font_meta())
                                                    .text_color(colors::text_secondary())
                                                    .child(name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex_shrink_0()
                                                    .text_size(crate::theme::font_meta())
                                                    .text_color(colors::text_muted())
                                                    .child(size.clone()),
                                            ),
                                    );
                                }
                                if let Some(more) = &more_label {
                                    list = list.child(
                                        div()
                                            .text_size(crate::theme::font_meta())
                                            .text_color(colors::text_muted())
                                            .child(more.clone()),
                                    );
                                }
                                body = body.child(list);
                            }
                            // The default footer is replaced on purpose: gpui-kit
                            // binds Enter to the OK handler, and "delete the folders
                            // I ticked" must not be one keystroke away. Without an
                            // `on_ok`, Enter falls back to the dialog default
                            // (close) — i.e. it cancels, like Escape. The delete
                            // button has to be clicked.
                            //
                            // Both buttons carry the same explicit width and do not
                            // shrink. `DialogClose` renders `size_full()`, so it
                            // stretched the cancel side across the whole footer
                            // once it sat in a flex row; a plain closing button of
                            // equal width keeps the pair centred and symmetric.
                            let footer = DialogFooter::new()
                                .justify_center()
                                .gap(space::x2())
                                .child(
                                    ui::dialog_button(
                                        Button::new("analysis-delete-cancel")
                                            .label(cancel_text)
                                            .on_click(|_, window, cx| {
                                                window.close_dialog(cx);
                                            }),
                                    )
                                    .min_w(px(120.)),
                                )
                                .child(
                                    ui::dialog_button(
                                        Button::new("analysis-delete-confirm")
                                            .label(ok_text)
                                            .danger(),
                                    )
                                    .min_w(px(120.))
                                    .on_click(
                                        move |_, window, cx| {
                                            store.update(cx, |store, cx| {
                                                store.cleanup_paths_recoverable(items.clone(), cx);
                                            });
                                            // The completion observer prunes the
                                            // deleted paths from the measured tree
                                            // and removes their marks, so a failed
                                            // item stays marked for a retry.
                                            window.close_dialog(cx);
                                        },
                                    ),
                                );
                            alert.title(title).child(body).footer(footer)
                        });
                    })),
            );
        }
        toolbar = toolbar.child(actions);

        let rows: Vec<AnyElement> = visible
            .iter()
            .map(|row| match row {
                VisibleRow::Dir { index, node } => {
                    self.render_dir_row(node, *index, total, i18n, cx)
                }
                VisibleRow::File { node } => self.render_file_row(node, total, i18n, cx),
            })
            .collect();

        let mut list = v_flex().children(rows);
        if current.children.is_empty() && current.files.is_empty() {
            list = list.child(
                div()
                    .py(space::x8())
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(ui::meta_text(i18n.analysis_empty_folder())),
            );
        } else if visible_count == 0 && query_active {
            // The folder has children, but none match the search.
            list = list.child(
                div()
                    .py(space::x8())
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(ui::meta_text(i18n.analysis_no_match())),
            );
        }

        let mut page = v_flex()
            .size_full()
            .min_h_0()
            .gap(space::x3())
            .child(header)
            .child(crumb_bar)
            .child(sub);
        // Page-level "since last time" line: below the view switch, above the
        // list or canvas. Only a root-level run with a stored baseline gets
        // one: the snapshot describes the whole home, so drilling into a
        // subfolder hides the line rather than making it look local. A zero
        // difference has nothing to say.
        let space_delta = self
            .space_delta
            .as_ref()
            .filter(|delta| shows_space_delta(self.trail.is_empty(), delta));
        if let Some(delta) = space_delta {
            let amount = signed_bytes(delta.total_delta);
            let amount = if delta.both_truncated {
                format!("{} {amount}", i18n.analysis_space_delta_about())
            } else {
                amount
            };
            let days = (report.scanned_at - delta.since).num_days();
            let days = (days >= 1).then_some(days);
            let color = if delta.grew {
                colors::warn_orange()
            } else if delta.shrank {
                colors::green()
            } else {
                colors::text_secondary()
            };
            let mut line = h_flex().items_center().gap(space::x3()).flex_wrap().child(
                div()
                    .text_size(crate::theme::font_meta())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(i18n.analysis_space_delta_since(days, &amount)),
            );
            for child in delta
                .children
                .iter()
                .filter(|child| child.delta_bytes != 0)
                .take(3)
            {
                line = line.child(
                    div()
                        .text_size(crate::theme::font_meta())
                        .text_color(colors::text_muted())
                        .child(i18n.analysis_space_delta_child(
                            &child.name,
                            &signed_bytes(child.delta_bytes),
                        )),
                );
            }
            page = page.child(line);
        }
        if graphic && current.hidden_children > 0 {
            // One line, above the canvas: what the cap keeps and what it folds
            // away. Both numbers in one sentence, so the list's own "N more"
            // line is suppressed in this mode instead of repeating it.
            page =
                page.child(
                    div()
                        .text_size(crate::theme::font_meta())
                        .text_color(colors::text_muted())
                        .child(i18n.analysis_graphic_capped(
                            current.children.len(),
                            current.hidden_children,
                        )),
                );
        }
        if graphic && current.hidden_files > 0 {
            page = page.child(
                div()
                    .text_size(crate::theme::font_meta())
                    .text_color(colors::text_muted())
                    .child(i18n.analysis_hidden_files(current.hidden_files)),
            );
        }
        if self.stale {
            // No "analyze again" link: the header button already is that
            // action once a delete lands (`stale` switches its label), so a
            // second copy here is two buttons for one job.
            page = page.child(
                h_flex()
                    .items_center()
                    .gap(space::x2())
                    .child(ui::meta_text(i18n.analysis_stale_notice())),
            );
        }
        // The bar is list-only while nothing is marked (the graphic has no
        // select-all), but a mark placed in the treemap still needs its count,
        // its total and its one destructive action in the same place.
        if !graphic || marked_count > 0 {
            page = page.child(toolbar);
        }
        let body = if graphic {
            self.render_graphic(&current, i18n, cx)
        } else {
            ui::scroll_y(div().w_full().pb(space::x4()).child(list)).into_any_element()
        };
        page.child(body).into_any_element()
    }
}

impl AnalysisView {
    /// Empty / loading / error state, shared by "no report yet" and "the trail
    /// no longer resolves".
    fn render_without_report(&mut self, cx: &mut Context<Self>) -> Div {
        let i18n = self.store.read(cx).i18n();
        if self.scanning {
            // The walk can take a while on a cold cache; the spinner without an
            // exit is what made a slow run look hung.
            return div().size_full().child(
                ui::empty_state_loading(i18n.analysis_analyzing(), i18n.analysis_analyzing_hint())
                    .child(
                        ui::action_button(
                            "analysis-cancel",
                            i18n.analysis_cancel(),
                            None,
                            false,
                            cx,
                        )
                        .on_click(cx.listener(|view, _, _, cx| view.cancel_analysis(cx))),
                    ),
            );
        }
        if let Some(error) = self.error.clone() {
            // Wrap the OS text instead of leading with it: the reason is the
            // interesting half, the io error is the diagnosis.
            return div().size_full().child(
                ui::empty_state_hint(
                    IconName::CircleAlert,
                    i18n.analysis_failed_title(),
                    i18n.analysis_scan_failed(&error),
                )
                .child(
                    ui::action_button(
                        "analysis-retry",
                        i18n.analysis_start(),
                        Some(IconName::ChartPie),
                        true,
                        cx,
                    )
                    .on_click(cx.listener(|view, _, _, cx| view.start_analysis(cx))),
                ),
            );
        }
        div().size_full().child(
            ui::empty_state_hint(
                IconName::HardDrive,
                i18n.analysis_empty_title(),
                i18n.analysis_empty_hint(),
            )
            .child(
                ui::action_button(
                    "analysis-empty-start",
                    i18n.analysis_start(),
                    Some(IconName::ChartPie),
                    true,
                    cx,
                )
                .on_click(cx.listener(|view, _, _, cx| view.start_analysis(cx))),
            ),
        )
    }

    /// Treemap body: one canvas for the current folder's direct subfolders
    /// and direct files. Folder blocks with contents drill in; file blocks are
    /// leaves that say "this file lives directly here".
    fn render_graphic(&self, current: &DirNode, i18n: I18n, cx: &mut Context<Self>) -> AnyElement {
        if current.children.is_empty() && current.files.is_empty() {
            return div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .child(ui::meta_text(i18n.analysis_empty_folder()))
                .into_any_element();
        }

        let mut items: Vec<TreemapItem> =
            Vec::with_capacity(current.children.len() + current.files.len());
        for (child_index, child) in current.children.iter().enumerate() {
            let size = child.size_human();
            let size_label = if child.partial && child.size_bytes > 0 {
                format!("~{size}")
            } else {
                size
            };
            items.push(TreemapItem {
                index: 0,
                drill_index: (!child.children.is_empty() || !child.files.is_empty())
                    .then_some(child_index),
                path: child.path.clone(),
                name: child.name.clone().into(),
                size_bytes: child.size_bytes,
                size_label: size_label.into(),
                is_file: false,
                marked: self.marked.contains(&child.path),
            });
        }
        for file in &current.files {
            items.push(TreemapItem {
                index: 0,
                drill_index: None,
                path: file.path.clone(),
                name: file.name.clone().into(),
                size_bytes: file.size_bytes,
                size_label: format_bytes(file.size_bytes).into(),
                is_file: true,
                marked: self.marked.contains(&file.path),
            });
        }
        items.sort_by(|a, b| {
            b.size_bytes
                .cmp(&a.size_bytes)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        for (position, item) in items.iter_mut().enumerate() {
            item.index = position;
        }
        let drillable = items.iter().any(|item| item.drill_index.is_some());

        let tiles: Rc<RefCell<Vec<TreemapTile>>> = Rc::new(RefCell::new(Vec::new()));
        let canvas_bounds: Rc<RefCell<Option<Bounds<Pixels>>>> = Rc::new(RefCell::new(None));

        let hover = self.graphic_hover.clone();
        let items_for_layout = items.clone();
        let tiles_for_layout = tiles.clone();
        let bounds_for_layout = canvas_bounds.clone();
        let tiles_for_paint = tiles.clone();

        let tile_fill = colors::bg_card();
        let file_fill = colors::bg_raised();
        let tile_border = colors::border();
        // The hover readout is a surface above the blocks: page-coloured fill
        // with the same hairline every block carries, so it separates from
        // white tiles in light and from the dark card in dark.
        let tooltip_fill = colors::bg_app();
        let tooltip_border = colors::border();
        let zero_fill = colors::accent_blue_bg();
        let zero_border = colors::accent_blue();
        let name_color = colors::text_primary();
        let size_color = colors::text_muted();
        // Same warning orange the delta line uses for growth: one colour for
        // "look here", never a new one.
        let mark_color = colors::warn_orange();
        let name_size = crate::theme::font_body();
        let meta_size = crate::theme::font_meta();

        let element = canvas(
            move |bounds, window, _| {
                *bounds_for_layout.borrow_mut() = Some(bounds);
                let width = bounds.size.width.as_f32();
                let height = bounds.size.height.as_f32();
                let mut laid_out = Vec::with_capacity(items_for_layout.len());
                let mut labels = Vec::new();
                if width > 0. && height > 0. {
                    let total: u64 = items_for_layout.iter().map(|item| item.size_bytes).sum();
                    let area = width as f64 * height as f64;
                    // Anything whose proportional tile would be smaller than
                    // one minimum block is not laid out with the big children:
                    // squarify would hand it a long thin sliver, which is not
                    // the block the product asked for and is easy to miss with
                    // a pointer. Those children get a shelf of fixed blocks
                    // along the bottom edge instead.
                    let floor = if area > 0. {
                        ((total as f64) * (TREEMAP_MIN_TILE as f64).powi(2) / area).ceil() as u64
                    } else {
                        1
                    };
                    let floor = floor.max(1);
                    let (small, large): (Vec<&TreemapItem>, Vec<&TreemapItem>) = items_for_layout
                        .iter()
                        .partition(|item| item.size_bytes < floor);

                    let pitch = TREEMAP_MIN_TILE + 2. * TREEMAP_GAP;
                    let per_row = ((width / pitch).floor() as usize).max(1);
                    let rows = small.len().div_ceil(per_row);
                    let shelf_h = (rows as f32 * pitch).min(height);
                    let map_h = (height - shelf_h).max(0.);

                    let weights: Vec<u64> = large.iter().map(|item| item.size_bytes).collect();
                    let rects = squarify(&weights, width, map_h);
                    for (item, rect) in large.iter().zip(rects.iter()) {
                        laid_out.push(TreemapTile {
                            index: item.index,
                            rect: *rect,
                            zero: item.size_bytes == 0,
                            is_file: item.is_file,
                            marked: item.marked,
                        });
                        // Draw the whole label or nothing: no clipped text.
                        let inner_w = rect.w - 2. * TREEMAP_LABEL_PAD;
                        let inner_h = rect.h - 2. * TREEMAP_LABEL_PAD;
                        let needed_h = name_size.as_f32() + TREEMAP_LABEL_GAP + meta_size.as_f32();
                        if inner_w <= 0. || inner_h < needed_h {
                            continue;
                        }
                        let name = shape_tile_text(
                            &item.name,
                            name_size,
                            FontWeight::SEMIBOLD,
                            name_color,
                            window,
                        );
                        let size = shape_tile_text(
                            &item.size_label,
                            meta_size,
                            FontWeight::NORMAL,
                            size_color,
                            window,
                        );
                        if name.width().as_f32() > inner_w || size.width().as_f32() > inner_w {
                            continue;
                        }
                        let x = bounds.origin.x + px(rect.x + TREEMAP_LABEL_PAD);
                        let y = bounds.origin.y + px(rect.y + TREEMAP_LABEL_PAD);
                        labels.push(TreemapLabel {
                            line: name,
                            origin: point(x, y),
                            line_height: name_size,
                        });
                        labels.push(TreemapLabel {
                            line: size,
                            origin: point(x, y + name_size + px(TREEMAP_LABEL_GAP)),
                            line_height: meta_size,
                        });
                    }
                    for (offset, item) in small.iter().enumerate() {
                        let col = offset % per_row;
                        let row = offset / per_row;
                        laid_out.push(TreemapTile {
                            index: item.index,
                            rect: TreemapRect {
                                x: col as f32 * pitch,
                                y: map_h + row as f32 * pitch,
                                w: TREEMAP_MIN_TILE,
                                h: TREEMAP_MIN_TILE,
                            },
                            zero: item.size_bytes == 0,
                            is_file: item.is_file,
                            marked: item.marked,
                        });
                    }
                }
                let mut tooltip: Option<TreemapTooltip> = None;
                if let Some(hover) = hover.as_ref() {
                    if width > 0. && height > 0. {
                        // A stale index (the trail moved under the pointer)
                        // draws nothing rather than naming the wrong folder.
                        if laid_out.iter().any(|tile| tile.index == hover.index) {
                            // Shape the two lines first: the panel is sized from
                            // what the text actually measures, so it can never
                            // clip a glyph.
                            let name = shape_tile_text(
                                &hover.name,
                                name_size,
                                FontWeight::SEMIBOLD,
                                name_color,
                                window,
                            );
                            let size_line = shape_tile_text(
                                &hover.size_label,
                                meta_size,
                                FontWeight::NORMAL,
                                size_color,
                                window,
                            );
                            let content_w = name.width().as_f32().max(size_line.width().as_f32());
                            let panel_w = (content_w + 2. * TREEMAP_TOOLTIP_PAD_X).min(width);
                            let panel_h = name_size.as_f32()
                                + TREEMAP_LABEL_GAP
                                + meta_size.as_f32()
                                + 2. * TREEMAP_TOOLTIP_PAD_Y;
                            // Down-right of the pointer, flipping at the right
                            // and bottom edges so the panel always stays whole.
                            let x = (hover.local.x.as_f32() + TREEMAP_TOOLTIP_OFFSET_X)
                                .min(width - panel_w)
                                .max(0.);
                            let y = {
                                let below = hover.local.y.as_f32() + TREEMAP_TOOLTIP_OFFSET_Y;
                                if below + panel_h <= height {
                                    below
                                } else {
                                    (hover.local.y.as_f32() - panel_h - TREEMAP_TOOLTIP_OFFSET_Y)
                                        .min((height - panel_h).max(0.))
                                        .max(0.)
                                }
                            };
                            let text_x = bounds.origin.x + px(x + TREEMAP_TOOLTIP_PAD_X);
                            let text_y = bounds.origin.y + px(y + TREEMAP_TOOLTIP_PAD_Y);
                            tooltip = Some(TreemapTooltip {
                                panel: TreemapRect {
                                    x,
                                    y,
                                    w: panel_w,
                                    h: panel_h,
                                },
                                name: TreemapLabel {
                                    line: name,
                                    origin: point(text_x, text_y),
                                    line_height: name_size,
                                },
                                size: TreemapLabel {
                                    line: size_line,
                                    origin: point(
                                        text_x,
                                        text_y + name_size + px(TREEMAP_LABEL_GAP),
                                    ),
                                    line_height: meta_size,
                                },
                            });
                        }
                    }
                }
                *tiles_for_layout.borrow_mut() = laid_out;
                TreemapPrepaint { labels, tooltip }
            },
            move |bounds, prepaint, window, cx| {
                for tile in tiles_for_paint.borrow().iter() {
                    let w = (tile.rect.w - 2. * TREEMAP_GAP).max(0.);
                    let h = (tile.rect.h - 2. * TREEMAP_GAP).max(0.);
                    if w <= 0. || h <= 0. {
                        continue;
                    }
                    let origin = point(
                        bounds.origin.x + px(tile.rect.x + TREEMAP_GAP),
                        bounds.origin.y + px(tile.rect.y + TREEMAP_GAP),
                    );
                    let rect = Bounds::new(origin, size(px(w), px(h)));
                    // Every block carries the same neutral hairline. Without
                    // it a white block on the page's near-white background is
                    // invisible, which is exactly what a 512-byte folder or a
                    // 12px block would be. The 0-byte case swaps in the accent
                    // pair so it reads as "measured nothing", not as hover.
                    let quad = if tile.zero {
                        fill(rect, zero_fill)
                            .border_widths(px(1.))
                            .border_color(zero_border)
                    } else {
                        fill(rect, if tile.is_file { file_fill } else { tile_fill })
                            .border_widths(px(1.))
                            .border_color(tile_border)
                    };
                    window.paint_quad(quad);
                    if tile.marked {
                        // A marked block must read as marked without hovering, so
                        // it carries a 2px warning stroke drawn inside its own
                        // bounds (neighbours are 2px apart, so nothing bleeds) and
                        // a corner badge when the block is big enough for one.
                        let t = 2.;
                        let mut stroke = |left: f32, top: f32, sw: f32, sh: f32| {
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(origin.x + px(left), origin.y + px(top)),
                                    size(px(sw), px(sh)),
                                ),
                                mark_color,
                            ));
                        };
                        stroke(0., 0., w, t);
                        stroke(0., h - t, w, t);
                        stroke(0., 0., t, h);
                        stroke(w - t, 0., t, h);
                        if w >= 24. && h >= 24. {
                            window.paint_quad(
                                fill(
                                    Bounds::new(
                                        point(origin.x + px(w - 12.), origin.y + px(4.)),
                                        size(px(8.), px(8.)),
                                    ),
                                    mark_color,
                                )
                                .corner_radii(radius::sm()),
                            );
                        }
                    }
                }
                for label in &prepaint.labels {
                    let _ = label.line.paint(
                        label.origin,
                        label.line_height,
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                }
                // The readout goes last: it is above the blocks and their
                // labels, which is the only way a 12px block's identity can be
                // read without clipping or covering it.
                if let Some(tip) = &prepaint.tooltip {
                    let origin = point(
                        bounds.origin.x + px(tip.panel.x),
                        bounds.origin.y + px(tip.panel.y),
                    );
                    let rect = Bounds::new(origin, size(px(tip.panel.w), px(tip.panel.h)));
                    window.paint_quad(
                        fill(rect, tooltip_fill)
                            .border_widths(px(1.))
                            .border_color(tooltip_border)
                            .corner_radii(radius::sm()),
                    );
                    for line in [&tip.name, &tip.size] {
                        let _ = line.line.paint(
                            line.origin,
                            line.line_height,
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    }
                }
            },
        );

        let click_tiles = tiles.clone();
        let click_bounds = canvas_bounds.clone();
        let click_items = items.clone();
        // Hover shares the click's hit test, so the readout always names the
        // block a click would drill into.
        let hover_tiles = tiles.clone();
        let hover_bounds = canvas_bounds.clone();
        let items_for_hover = items.clone();
        let treemap = div()
            .id("analysis-treemap")
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .when(drillable, |el| el.cursor_pointer())
            .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                let Some(bounds) = *hover_bounds.borrow() else {
                    return;
                };
                let local = event.position - bounds.origin;
                // No tile under the pointer (a 2px gap between blocks, or the
                // margin after the last shelf row): keep the current readout
                // instead of flickering it off while sweeping.
                let Some(index) = hit_tile(&hover_tiles.borrow(), local) else {
                    return;
                };
                let Some(item) = items_for_hover.iter().find(|item| item.index == index) else {
                    return;
                };
                let next = GraphicHover {
                    index,
                    name: tooltip_name(&item.name).into(),
                    size_label: item.size_label.clone(),
                    local,
                };
                // A different block re-identifies the readout; the same block
                // only moves it once the pointer has travelled a step, so
                // moving inside one block is nearly free.
                let changed = match &view.graphic_hover {
                    Some(prev) if prev.index == index => {
                        let dx = (prev.local.x - local.x).as_f32().abs();
                        let dy = (prev.local.y - local.y).as_f32().abs();
                        dx.max(dy) >= TREEMAP_TOOLTIP_FOLLOW
                    }
                    _ => true,
                };
                if changed {
                    view.graphic_hover = Some(next);
                    cx.notify();
                }
            }))
            .on_mouse_exit(cx.listener(|view, _, _, cx| {
                if view.graphic_hover.take().is_some() {
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |view, event: &ClickEvent, _, cx| {
                let Some(bounds) = *click_bounds.borrow() else {
                    return;
                };
                let local = event.position() - bounds.origin;
                let Some(index) = hit_tile(&click_tiles.borrow(), local) else {
                    return;
                };
                // Same drill and breadcrumb as a list row: append the child
                // index to the trail. Files and leaf folders have nowhere to go.
                // Left click never marks: marks come from the context menu, so
                // the drill stays exactly as it was.
                let Some(child_index) = click_items.get(index).and_then(|item| item.drill_index)
                else {
                    return;
                };
                view.trail.push(child_index);
                view.hovered_row = None;
                // The marks belong to the page's batch, not to this layer, so a
                // drill keeps them (and the readout would name another folder).
                view.graphic_hover = None;
                cx.notify();
            }));
        // Right-click hit-tests the press position against the laid-out tiles,
        // not the hover state: the readout deliberately keeps its last block
        // over a 2px gap or the empty margin, so a menu built from it could
        // offer to mark a folder the pointer is not on. A miss returns the menu
        // untouched — gpui-component never draws or focuses an empty menu, so a
        // right click on blank canvas opens nothing at all.
        let menu_tiles = tiles.clone();
        let menu_bounds = canvas_bounds.clone();
        let menu_items = items.clone();
        let open_label = i18n.open_location();
        let copy_label = i18n.copy_path();
        let mark_label = i18n.analysis_menu_mark();
        let unmark_label = i18n.analysis_menu_unmark();
        let view_entity = cx.entity();
        treemap
            .child(element.size_full())
            .context_menu(move |menu, window, cx| {
                let Some(bounds) = *menu_bounds.borrow() else {
                    return menu;
                };
                let local = window.mouse_position() - bounds.origin;
                let Some(index) = hit_tile(&menu_tiles.borrow(), local) else {
                    return menu;
                };
                let Some(item) = menu_items.get(index) else {
                    return menu;
                };
                let path = &item.path;
                // The mark state is read when the menu is built, so the entry
                // always offers the opposite of what the entry is now.
                let marked = view_entity.read(cx).marked.contains(path);
                let open_target = ui::folder_open_target(path);
                let path_text = path.display().to_string();
                let menu_path = path.clone();
                let menu_name = item.name.to_string();
                let size_bytes = item.size_bytes;
                let view_entity = view_entity.clone();
                menu.item(
                    PopupMenuItem::new(open_label)
                        .icon(Icon::new(ui::ACTION_OPEN_FOLDER))
                        .on_click(move |_, _, _| {
                            open::that(&open_target).ok();
                        }),
                )
                .item(
                    PopupMenuItem::new(copy_label)
                        .icon(Icon::new(IconName::Copy))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(path_text.clone()));
                        }),
                )
                .item(
                    PopupMenuItem::new(if marked { unmark_label } else { mark_label })
                        .icon(Icon::new(if marked {
                            IconName::CircleCheck
                        } else {
                            IconName::Minus
                        }))
                        .on_click(move |_, _, cx| {
                            view_entity.update(cx, |view, cx| {
                                view.marked.toggle(
                                    menu_path.clone(),
                                    menu_name.clone(),
                                    size_bytes,
                                );
                                cx.notify();
                            });
                        }),
                )
            })
            .into_any_element()
    }

    fn render_dir_row(
        &self,
        child: &DirNode,
        index: usize,
        total: u64,
        i18n: I18n,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = child.path.clone();
        let share = child.share_of(total);
        let marked = self.marked.contains(&path);
        let hovered = self.hovered_row.as_deref() == Some(path.as_path());
        // A folder whose only content is files is still worth opening: the
        // next layer lists those files, so drill-in is not limited to folders
        // that happen to contain subfolders.
        let drillable = !child.children.is_empty() || !child.files.is_empty();
        let meta = i18n.analysis_row_meta(
            child.direct_files,
            child.children.len() + child.hidden_children,
        );
        let size = child.size_human();
        // A partial size is a lower bound. The tilde belongs to the number, not
        // to the folder name, and a lower-bound number is not comparable to an
        // exact one, so it steps back to muted (product review of #4).
        let (size_label, size_color) = if child.partial && child.size_bytes > 0 {
            (format!("~{size}"), colors::text_muted())
        } else {
            (size, colors::text_primary())
        };
        let share_label = i18n.analysis_share(share);
        let row_id = eid(format!("analysis-row-{}", path.display()));
        let mut child_trail = self.trail.clone();
        child_trail.push(index);
        let trail_for_open = child_trail;

        let name_block = v_flex()
            .flex_1()
            .min_w_0()
            .gap(space::x1())
            .child(
                h_flex().gap(space::x1()).items_center().child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(crate::theme::font_title())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors::text_primary())
                        .child(child.name.clone()),
                ),
            )
            .child(
                div()
                    .text_size(crate::theme::font_body())
                    .text_color(colors::text_secondary())
                    .child(meta),
            );

        // An always-present, fixed-width arrow slot: leaf rows leave it empty so
        // every row's size and share columns land on the same vertical line.
        let arrow = if drillable {
            Icon::new(IconName::ChevronRight)
                .with_size(px(16.))
                .text_color(colors::text_muted())
                .into_any_element()
        } else {
            div().into_any_element()
        };

        // Visible "open this folder" on the row itself: the context menu always
        // had it, but nothing advertised it. The slot is always there so the
        // size / share / arrow columns never shift; the button only exists on
        // hover or on a marked row. It is *not* merely transparent when hidden:
        // a 28px invisible click target on every row would open Explorer from
        // what looks like empty space.
        let open_row = {
            let slot = div().flex_shrink_0().w(px(28.)).flex().justify_center();
            if hovered || marked {
                let target = ui::folder_open_target(&path);
                slot.child(
                    Button::new(eid(format!("analysis-open-{}", path.display())))
                        .icon(Icon::new(ui::ACTION_OPEN_FOLDER).with_size(px(16.)))
                        .ghost()
                        .w(px(28.))
                        .h(px(28.))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            open::that(&target).ok();
                        }),
                )
            } else {
                slot
            }
        };

        // Everything right of the checkbox is one click target, so the whole row
        // drills in. The checkbox and the open button are siblings that stop
        // propagation, so neither of them navigates.
        let trailing = h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(space::x3())
            .child(
                Icon::new(IconName::Folder)
                    .with_size(px(18.))
                    .text_color(colors::text_muted()),
            )
            .child(name_block)
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(96.))
                    .text_right()
                    .text_size(crate::theme::font_title())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(size_color)
                    .child(size_label),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(48.))
                    .text_right()
                    .text_size(crate::theme::font_meta())
                    .text_color(colors::text_muted())
                    .child(share_label),
            )
            .child(open_row)
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(16.))
                    .flex()
                    .justify_center()
                    .child(arrow),
            );

        let row = h_flex()
            .id(row_id)
            .relative()
            .h(analysis_row_height())
            .w_full()
            .px(space::x3())
            .gap(space::x3())
            .items_center()
            .when(drillable, |el| {
                el.cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.trail = trail_for_open.clone();
                        // Marks belong to the page's batch, not to this layer.
                        view.hovered_row = None;
                        cx.notify();
                    }))
            })
            // The inline open button is only visible on the row under the
            // pointer, so the row has to track that.
            .on_hover(cx.listener({
                let path = path.clone();
                move |view, hovered: &bool, _, cx| {
                    let next = hovered.then(|| path.clone());
                    if view.hovered_row != next {
                        view.hovered_row = next;
                        cx.notify();
                    }
                }
            }))
            // Flat list, same baseline as Cleanup and Large files: no row card,
            // a hairline between rows, white page showing through.
            .border_b_1()
            .border_color(colors::border())
            // The share fill must not read as a selection highlight, so the
            // only accent on a row is the one that *is* a selection: a faint
            // accent wash when the row is ticked (product review of #4).
            .when(marked, |el| el.bg(colors::accent_blue().opacity(0.06)))
            .child(ui::share_bar(share, colors::text_muted()))
            .child(
                Checkbox::new(eid(format!("analysis-sel-{}", path.display())))
                    .checked(marked)
                    .cursor_pointer()
                    .on_click(cx.listener({
                        let path = path.clone();
                        let name = child.name.clone();
                        let size_bytes = child.size_bytes;
                        move |view, checked, _, cx| {
                            // Ticking must never drill in: stop the click before it
                            // reaches the row's open handler. The size is captured
                            // now, so the batch total never depends on a later walk.
                            cx.stop_propagation();
                            if *checked {
                                view.marked.insert(path.clone(), name.clone(), size_bytes);
                            } else {
                                view.marked.remove(&path);
                            }
                            cx.notify();
                        }
                    })),
            )
            .child(trailing);

        row_ctx_menu(
            row,
            &path,
            &child.name,
            child.size_bytes,
            marked,
            &i18n,
            cx.entity(),
        )
        .into_any_element()
    }

    /// One direct file row. Same columns and mark controls as folder rows, but
    /// it is a leaf (no chevron, no drill) so clicking into a folder shows its
    /// real contents instead of only subfolders.
    fn render_file_row(
        &self,
        file: &FileNode,
        total: u64,
        i18n: I18n,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let path = file.path.clone();
        let share = if total == 0 {
            0.
        } else {
            (file.size_bytes as f64 / total as f64).clamp(0., 1.) as f32
        };
        let marked = self.marked.contains(&path);
        let hovered = self.hovered_row.as_deref() == Some(path.as_path());
        let meta = i18n.analysis_row_file_meta();
        let size_label = format_bytes(file.size_bytes);
        let size_color = colors::text_primary();
        let share_label = i18n.analysis_share(share);
        let row_id = eid(format!("analysis-row-{}", path.display()));

        let name_block = v_flex()
            .flex_1()
            .min_w_0()
            .gap(space::x1())
            .child(
                h_flex().gap(space::x1()).items_center().child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(crate::theme::font_title())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors::text_primary())
                        .child(file.name.clone()),
                ),
            )
            .child(
                div()
                    .text_size(crate::theme::font_body())
                    .text_color(colors::text_secondary())
                    .child(meta),
            );

        let open_row = {
            let slot = div().flex_shrink_0().w(px(28.)).flex().justify_center();
            if hovered || marked {
                let target = ui::folder_open_target(&path);
                slot.child(
                    Button::new(eid(format!("analysis-open-{}", path.display())))
                        .icon(Icon::new(ui::ACTION_OPEN_FOLDER).with_size(px(16.)))
                        .ghost()
                        .w(px(28.))
                        .h(px(28.))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            open::that(&target).ok();
                        }),
                )
            } else {
                slot
            }
        };

        let trailing = h_flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(space::x3())
            .child(
                Icon::new(IconName::File)
                    .with_size(px(18.))
                    .text_color(colors::text_muted()),
            )
            .child(name_block)
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(96.))
                    .text_right()
                    .text_size(crate::theme::font_title())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(size_color)
                    .child(size_label),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(48.))
                    .text_right()
                    .text_size(crate::theme::font_meta())
                    .text_color(colors::text_muted())
                    .child(share_label),
            )
            .child(open_row)
            .child(div().flex_shrink_0().w(px(16.)).flex().justify_center());

        let row = h_flex()
            .id(row_id)
            .relative()
            .h(analysis_row_height())
            .w_full()
            .px(space::x3())
            .gap(space::x3())
            .items_center()
            .on_hover(cx.listener({
                let path = path.clone();
                move |view, hovered: &bool, _, cx| {
                    let next = hovered.then(|| path.clone());
                    if view.hovered_row != next {
                        view.hovered_row = next;
                        cx.notify();
                    }
                }
            }))
            .border_b_1()
            .border_color(colors::border())
            .when(marked, |el| el.bg(colors::accent_blue().opacity(0.06)))
            .child(ui::share_bar(share, colors::text_muted()))
            .child(
                Checkbox::new(eid(format!("analysis-sel-{}", path.display())))
                    .checked(marked)
                    .cursor_pointer()
                    .on_click(cx.listener({
                        let path = path.clone();
                        let name = file.name.clone();
                        let size_bytes = file.size_bytes;
                        move |view, checked, _, cx| {
                            cx.stop_propagation();
                            if *checked {
                                view.marked.insert(path.clone(), name.clone(), size_bytes);
                            } else {
                                view.marked.remove(&path);
                            }
                            cx.notify();
                        }
                    })),
            )
            .child(trailing);

        row_ctx_menu(
            row,
            &path,
            &file.name,
            file.size_bytes,
            marked,
            &i18n,
            cx.entity(),
        )
        .into_any_element()
    }
}

/// Address a folder path in the pruned tree; if the folder itself was deleted,
/// fall back to the nearest surviving ancestor so the view lands on its parent
/// instead of dumping the user back at the root.
fn nearest_trail(report: &AnalysisReport, path: &Path) -> Option<Vec<usize>> {
    let mut probe = path.to_path_buf();
    loop {
        if let Some(trail) = report.trail_for_path(&probe) {
            return Some(trail);
        }
        let parent = probe.parent()?.to_path_buf();
        if parent == probe {
            return None;
        }
        probe = parent;
    }
}

/// Right-click menu shared by the list rows and the treemap blocks: the
/// open / copy pair every path-bearing row has, plus the mark toggle only this
/// page has. `marked` is read at render time, so the entry always offers the
/// opposite of what the row is now.
fn row_ctx_menu<E>(
    row: E,
    path: &Path,
    name: &str,
    size_bytes: u64,
    marked: bool,
    i18n: &I18n,
    view: Entity<AnalysisView>,
) -> impl IntoElement
where
    E: InteractiveElement + ParentElement + Styled + IntoElement + 'static,
{
    let open_target = ui::folder_open_target(path);
    let path_text = path.display().to_string();
    let menu_path = path.to_path_buf();
    let menu_name = name.to_string();
    let open_label = i18n.open_location();
    let copy_label = i18n.copy_path();
    let mark_label = if marked {
        i18n.analysis_menu_unmark()
    } else {
        i18n.analysis_menu_mark()
    };
    row.context_menu(move |menu, _, _| {
        let open_target = open_target.clone();
        let path_text = path_text.clone();
        let menu_path = menu_path.clone();
        let menu_name = menu_name.clone();
        let view = view.clone();
        menu.item(
            PopupMenuItem::new(open_label)
                .icon(Icon::new(ui::ACTION_OPEN_FOLDER))
                .on_click(move |_, _, _| {
                    open::that(&open_target).ok();
                }),
        )
        .item(
            PopupMenuItem::new(copy_label)
                .icon(Icon::new(IconName::Copy))
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(path_text.clone()));
                }),
        )
        .item(PopupMenuItem::new(mark_label).on_click(move |_, _, cx| {
            view.update(cx, |view, cx| {
                view.marked
                    .toggle(menu_path.clone(), menu_name.clone(), size_bytes);
                cx.notify();
            });
        }))
    })
}

/// Analysis rows are user-picked folders or files, not rule matches: `R016` is
/// the generic "confirm it is not important" description the large-file view
/// also uses. It never reaches the history record (which stores path + reason
/// only).
///
/// The name and the size come from the mark, not from the tree: a mark placed
/// two folders ago must still produce the entry the user picked.
fn marked_item(path: &Path, marked: &MarkedEntry) -> ScanItem {
    ScanItem {
        id: format!("analysis-{}", path.display()),
        path: path.to_path_buf(),
        name: marked.name.clone(),
        size_bytes: marked.size_bytes,
        stack: TechStack::Other,
        risk: RiskLevel::Caution,
        category: CleanupCategory::AnalysisItem,
        description: RuleDescription::R016,
        project_root: path.parent().map(Path::to_path_buf),
        last_modified: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn delta(total_delta: i64) -> SpaceDelta {
        SpaceDelta {
            since: Utc::now(),
            total_delta,
            grew: total_delta > 0,
            shrank: total_delta < 0,
            added: Vec::new(),
            removed: Vec::new(),
            both_truncated: true,
            children: Vec::new(),
        }
    }

    #[test]
    fn the_space_delta_line_needs_a_root_view_and_a_nonzero_change() {
        assert!(shows_space_delta(true, &delta(820)));
        assert!(shows_space_delta(true, &delta(-820)));
        // Double-clicking analyze twice with nothing changed must not print
        // "0 B vs earlier today".
        assert!(!shows_space_delta(true, &delta(0)));
        // Drilling into a folder hides the line; it describes the whole root.
        assert!(!shows_space_delta(false, &delta(820)));
        assert!(!shows_space_delta(false, &delta(0)));
    }
}
