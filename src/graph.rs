use crate::{
    app::{Command, Controller, Workspace},
    style::*,
};
use nsh_core::{TouchEvent, TouchPhase, prelude::*};
use std::cmp::Reverse;

struct Node {
    title: String,
    degree: usize,
    position: Point<f32>,
    center: Point<Points>,
    neighbor: bool,
}

struct Graph {
    nodes: Vec<Node>,
    edges: Vec<(usize, usize)>,
    priority: Vec<usize>,
    span: Point<f32>,
    active: Option<usize>,
}

// Start with evenly spaced sites on a disk, hubs first. Short springs bring
// linked notes together. Repulsion only needs to check the eight adjacent
// cells and the current cell, even when the project contains thousands of notes.
fn arrange(nodes: &mut [Node], edges: &[(usize, usize)], priority: &[usize]) -> Point<f32> {
    for (rank, &i) in priority.iter().enumerate() {
        let (sin, cos) = (rank as f32 * 2.399_963 + 0.38).sin_cos();
        nodes[i].position = point(cos, sin) * (0.72 * (rank as f32).sqrt());
    }
    if !edges.is_empty() {
        let side = 2 * (nodes.len() as f32).sqrt().ceil() as usize + 5;
        let mut cells = vec![Vec::<usize>::new(); side * side];
        let cell = |v: f32| {
            (v.floor() as isize + (side / 2) as isize).clamp(1, side as isize - 2) as usize
        };
        for step in 0..32 {
            // Release the springs for the last few passes to leave room for labels.
            if step < 26 {
                for &(a, b) in edges {
                    let d = nodes[b].position - nodes[a].position;
                    let distance = d.x.hypot(d.y);
                    if distance > 1.0 {
                        let pull = d * (0.24 * (distance - 1.).min(2.) / distance);
                        let a = &mut nodes[a];
                        a.position += pull / a.degree as f32;
                        let b = &mut nodes[b];
                        b.position -= pull / b.degree as f32;
                    }
                }
            }
            cells.iter_mut().for_each(Vec::clear);
            for i in 0..nodes.len() {
                let x = cell(nodes[i].position.x);
                let y = cell(nodes[i].position.y);
                for row in y - 1..=y + 1 {
                    for col in x - 1..=x + 1 {
                        for &j in &cells[row * side + col] {
                            let d = nodes[i].position - nodes[j].position;
                            let squared = d.x * d.x + d.y * d.y;
                            if squared < 1. {
                                let push = if squared == 0. {
                                    point(0.5, 0.)
                                } else {
                                    d * (0.5 / squared.sqrt() - 0.5)
                                };
                                nodes[i].position += push;
                                nodes[j].position -= push;
                            }
                        }
                    }
                }
                cells[y * side + x].push(i);
            }
        }
    }
    let mut min = point(0_f32, 0_f32);
    let mut max = min;
    for node in &mut *nodes {
        node.position.x *= 1.5;
        let p = node.position;
        min = point(min.x.min(p.x), min.y.min(p.y));
        max = point(max.x.max(p.x), max.y.max(p.y));
    }
    let center = (min + max) * 0.5;
    for node in nodes {
        node.position -= center;
    }
    (max - min).map(|span| span.max(1.))
}

fn visible_segment(
    bounds: Bounds<Points>,
    from: Point<Points>,
    delta: Point<Points>,
) -> Option<(f32, f32)> {
    let (mut start, mut end) = (0_f32, 1_f32);
    for (p, d, min, max) in [
        (from.x, delta.x, bounds.left(), bounds.right()),
        (from.y, delta.y, bounds.top(), bounds.bottom()),
    ] {
        if d == px(0.) {
            if p < min || p > max {
                return None;
            }
        } else {
            let a = f32::from(min - p) / f32::from(d);
            let b = f32::from(max - p) / f32::from(d);
            start = start.max(a.min(b));
            end = end.min(a.max(b));
        }
    }
    (start < end).then_some((start, end))
}

#[derive(Default, Clone, Copy, PartialEq)]
struct Camera {
    viewport: Size<Points>,
    pan: Point<Points>,
    zoom: f32,
    hover: Option<usize>,
    floating: Option<usize>,
}

// The canvas moves only the painted node. Its hit target and layout stay
// anchored, so a stationary pointer cannot trigger repeated enter/leave events.
#[derive(Clone, Copy)]
struct NodeMotion {
    x: AnimatedValue,
    y: AnimatedValue,
}

impl NodeMotion {
    fn new() -> Self {
        Self {
            x: animated_value(0.),
            y: animated_value(0.),
        }
    }

    fn follow(self, offset: Option<Point<Points>>) {
        if reduce_motion() {
            self.x.set(0.);
            self.y.set(0.);
            return;
        }
        let (x, y) = offset.map_or((0., 0.), |p| (p.x.0 * 0.18, -6. + p.y.0 * 0.12));
        let spring = Spring::new(320.).damping_ratio(0.9);
        let _ = self.x.spring(x, spring);
        let _ = self.y.spring(y, spring);
    }
}

impl Camera {
    fn zoom_at(&mut self, anchor: Point<Points>, factor: f32) {
        let next = (self.zoom * factor).clamp(0.12, 12.);
        let center = point(self.viewport.width, self.viewport.height) * 0.5;
        let diff = anchor - center;
        self.pan = diff - (diff - self.pan) * (next / self.zoom);
        self.zoom = next;
    }
}

impl Graph {
    fn new(ws: &Workspace) -> Self {
        let project = ws.library.project();
        let mut nodes: Vec<_> = project
            .notes
            .iter()
            .map(|n| Node {
                title: n.key.replace(['\n', '\r'], " "),
                degree: 0,
                position: Point::default(),
                center: Point::default(),
                neighbor: false,
            })
            .collect();
        let edges = project.edges();
        for &(a, b) in &edges {
            nodes[a].degree += 1;
            nodes[b].degree += 1;
        }
        let mut priority: Vec<_> = (0..nodes.len()).collect();
        priority
            .sort_unstable_by_key(|&i| (Reverse(nodes[i].degree), Some(i) != project.active, i));
        let span = arrange(&mut nodes, &edges, &priority);
        if let Some(rank) = priority.iter().position(|&i| Some(i) == project.active) {
            priority[..=rank].rotate_right(1);
        }
        Self {
            nodes,
            edges,
            priority,
            span,
            active: project.active,
        }
    }

    fn hit(&self, p: Point<Points>) -> Option<usize> {
        self.nodes
            .iter()
            .enumerate()
            .filter_map(|(i, node)| {
                let d = node.center - p;
                let dist = d.x.0.hypot(d.y.0);
                (dist < 17.).then_some((i, dist))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    fn draw(&mut self, cam: Camera, ui: Colors, float: NodeMotion) -> Painter {
        let area = bounds(Point::default(), cam.viewport);
        let w = cam.viewport.width.0;
        let h = cam.viewport.height.0;
        let mut pen = Painter::new();
        if w < 1. || h < 1. {
            return pen;
        }
        let fit = ((w - 140.).max(w * 0.55) / self.span.x)
            .min((h - 165.).max(h * 0.55) / self.span.y)
            .min(210.);
        for node in &mut self.nodes {
            node.center = area.center() + cam.pan + node.position.map(|v| px(v * fit * cam.zoom));
            node.neighbor = false;
        }
        let focus = cam.hover.or(self.active);
        for highlighted in [false, true] {
            pen = pen
                .begin_path()
                .stroke_style(rgb(if highlighted { ui.accent } else { ui.line }))
                .line_width(if highlighted { 1.6 } else { 1. });
            for &(a, b) in &self.edges {
                if (focus == Some(a) || focus == Some(b)) != highlighted {
                    continue;
                }
                if highlighted {
                    self.nodes[a].neighbor = true;
                    self.nodes[b].neighbor = true;
                }
                let p = self.nodes[a].center;
                if a == b {
                    pen = pen.move_to(p.x + px(16.), p.y - px(16.)).arc(
                        p.x,
                        p.y - px(16.),
                        16.,
                        0.,
                        std::f32::consts::TAU,
                    );
                    continue;
                }
                let d = self.nodes[b].center - p;
                if let Some((lo, hi)) = visible_segment(area, p, d) {
                    let start = p + d * lo;
                    let end = p + d * hi;
                    pen = pen.move_to(start.x, start.y).line_to(end.x, end.y);
                }
            }
            pen = pen.stroke();
        }
        let mut taken = vec![];
        for (i, node) in self.nodes.iter().enumerate() {
            let c = node.center;
            if !area.dilate(px(20.)).contains(&c) {
                continue;
            }
            let marked = Some(i) == focus;
            let ink = if marked {
                ui.accent
            } else if node.neighbor {
                ui.text
            } else {
                ui.muted
            };
            let r = if marked {
                8.
            } else {
                4.5 + (node.degree as f32).sqrt().min(4.)
            };
            if marked {
                pen = pen.begin_path().fill_style(rgb(ui.highlight));
                pen = if cam.floating == Some(i) {
                    let radius = float.y.interpolate(&[-6., 0.], &[22., 17.]);
                    pen.arc(c.x, c.y, &radius, 0., std::f32::consts::TAU)
                } else {
                    pen.arc(c.x, c.y, 17., 0., std::f32::consts::TAU)
                }
                .fill();
            }
            if cam.floating == Some(i) {
                pen = pen.save().translate(&float.x, &float.y);
            }
            pen = pen
                .begin_path()
                .fill_style(rgb(ink))
                .arc(c.x, c.y, r, 0., std::f32::consts::TAU)
                .fill();
            if cam.floating == Some(i) {
                pen = pen.restore();
            }
            taken.push(bounds(c - point(px(10.), px(10.)), size(px(20.), px(20.))));
        }
        let font = "14px system-ui";
        pen = pen.font(font);
        for &i in focus
            .iter()
            .chain(self.priority.iter().filter(|&&i| Some(i) != focus))
        {
            let n = &self.nodes[i];
            if !area.contains(&n.center) {
                continue;
            }
            let emphasis = focus == Some(i);
            if !emphasis && !n.neighbor && (cam.hover.is_some() || fit * cam.zoom < 44.) {
                continue;
            }
            let width = measure_text(font, &n.title).0.min(174.);
            let x = (n.center.x.0 - width / 2.).clamp(8., (w - width - 8.).max(8.));
            let y = if n.center.y.0 > h - 54. {
                n.center.y.0 - 28.
            } else {
                n.center.y.0 + 34.
            };
            let rect = bounds(
                point(px(x - 5.), px(y - 17.)),
                size(px(width + 10.), px(23.)),
            );
            if !emphasis && taken.iter().any(|other| rect.intersects(other)) {
                continue;
            }
            taken.push(rect);
            if cam.floating == Some(i) {
                pen = pen.save().translate(&float.x, &float.y);
            }
            pen = pen
                .fill_style(rgb(ui.paper))
                .begin_path()
                .round_rect(rect, px(6.))
                .fill()
                .fill_style(rgb(if emphasis { ui.accent } else { ui.secondary }))
                .fill_text_max_width(&n.title, x, y, px(width.max(1.)));
            if cam.floating == Some(i) {
                pen = pen.restore();
            }
        }
        pen
    }
}

impl Controller {
    pub fn graph(self, ws: &Workspace) -> View {
        let ui = colors();
        if ws.library.project().notes.is_empty() {
            return view()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(18.))
                .child(Icon::Graph.draw(34., ui.accent))
                .child(label("No notes to connect yet", 18., ui.text))
                .child(self.creation_button(crate::palette::Mode::New, |open| {
                    primary("New note", Icon::Plus, open)
                }));
        }
        let graph = stored(Graph::new(ws));
        let project = ws.library.current;
        let cam = signal(Camera {
            zoom: 1.,
            ..Default::default()
        });
        let drag = stored(None);
        let float = NodeMotion::new();
        let surface = canvas(move || graph.with(|g| g.draw(cam.get(), ui, float)))
            .test_id("network")
            .size_full()
            .on_layout(move |b: &Bounds<Points>| cam.update(|c| c.viewport = b.size))
            .on_mouse_move(move |e: &MouseEvent| {
                let (hover, offset) = graph.with(|g| {
                    let hover = g.hit(e.position);
                    (hover, hover.map(|i| e.position - g.nodes[i].center))
                });
                let previous = cam.get_untracked().hover;
                if hover != previous {
                    cam.update(|c| {
                        c.hover = hover;
                        if hover.is_some() {
                            c.floating = hover;
                        }
                    });
                }
                if hover.is_some() || previous.is_some() {
                    if hover.is_some() && previous != hover {
                        float.x.set(0.);
                        float.y.set(0.);
                    }
                    float.follow(offset);
                }
            })
            .on_mouse_leave(move |_: &MouseEvent| {
                cam.update(|c| c.hover = None);
                float.follow(None);
            })
            .on_wheel(move |e: &WheelEvent| {
                cam.update(|c| c.zoom_at(e.position, (-e.delta.points(px(22.)).y.0 * 0.004).exp()))
            })
            .on_pinch(move |e: &PinchEvent| cam.update(|c| c.zoom_at(e.position, 1. + e.delta.0)))
            .on_touch(move |e: &TouchEvent| {
                if e.points.len() != 1 {
                    drag.replace(None);
                    return;
                }
                let p = e.points[0].location;
                match e.phase {
                    TouchPhase::Start => {
                        drag.replace(Some((p, cam.get_untracked().pan)));
                    }
                    TouchPhase::Move => {
                        if let Some((from, origin)) = drag.get() {
                            let shift = p - from;
                            if shift.x.0.hypot(shift.y.0) > 3. {
                                cam.update(|c| c.pan = origin + shift);
                            }
                        }
                    }
                    _ => {
                        drag.replace(None);
                    }
                }
            })
            .on_press(move |e: &PressEvent| {
                if let Some(note) = graph.with(|g| g.hit(e.position)) {
                    self.go(Command::Open {
                        project,
                        note,
                        edit: false,
                    });
                }
            });
        let zoom = move |factor: f32| {
            cam.update(|c| c.zoom_at(point(c.viewport.width, c.viewport.height) * 0.5, factor))
        };
        let dock = row()
            .absolute()
            .bottom(px(20.))
            .right(px(20.))
            .p(px(3.))
            .bg(rgb(ui.surface))
            .rounded(px(10.))
            .child(tool(Icon::Minus, "Zoom out", move || zoom(0.8)))
            .child(
                button("Reset view", move || {
                    cam.update(|c| {
                        c.pan = Point::default();
                        c.zoom = 1.;
                    })
                })
                .w(px(58.))
                .child(
                    text(move || SharedString::from(format!("{:.0}%", cam.get().zoom * 100.)))
                        .text_size(px(13.))
                        .text_color(rgb(ui.secondary)),
                ),
            )
            .child(tool(Icon::Plus, "Zoom in", move || zoom(1.25)));
        view()
            .flex_1()
            .overflow_hidden()
            .child(surface)
            .child(dock)
            .child(dynamic(move || {
                (window().width.0 > 680.).then(|| {
                    let hint = match cam.get().hover {
                        Some(i) => graph.with(|g| {
                            format!(
                                "{}   ·   {}",
                                g.nodes[i].title,
                                plural(g.nodes[i].degree, "link")
                            )
                        }),
                        None => "Drag to pan   ·   Scroll to zoom   ·   Click to open".into(),
                    };
                    label(hint, 12., ui.muted)
                        .absolute()
                        .left(px(24.))
                        .bottom(px(31.))
                        .max_w(relative(0.58))
                        .truncate()
                })
            }))
    }
}
#[cfg(test)]
mod tests {
    use super::{Bounds, Node, Point, arrange, point, px, size, visible_segment};

    #[test]
    fn links_crossing_the_view_survive_when_both_notes_are_offscreen() {
        let bounds = Bounds::new(point(px(40.), px(80.)), size(px(200.), px(100.)));
        let from = point(px(340.), px(130.));
        let across = point(px(-400.), px(0.));
        assert_eq!(visible_segment(bounds, from, across), Some((0.25, 0.75)));
        assert_eq!(visible_segment(bounds, from, point(px(0.), px(80.))), None);
    }

    #[test]
    fn arrange_handles_empty_singleton_and_self_loops_with_finite_span() {
        let span = arrange(&mut [], &[], &[]);
        assert!(span.x.is_finite() && span.x >= 1. && span.y.is_finite() && span.y >= 1.);

        let mut single = vec![Node {
            title: "Solo".into(),
            degree: 2,
            position: Point::default(),
            center: Point::default(),
            neighbor: false,
        }];
        let span = arrange(&mut single, &[(0, 0)], &[0]);
        assert!(span.x.is_finite() && span.y.is_finite());
        assert!(single[0].position.x.is_finite() && single[0].position.y.is_finite());
    }
}
