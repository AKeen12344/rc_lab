//! Automatic label arrangement for rendered scenes.
//!
//! QSPICE stores every label where it wants it, and the scene builder places each one
//! exactly there. This pass runs afterwards, on the scene the page renders, and nudges
//! labels apart when their boxes overlap. The parsed document and the `.qsch` bytes keep
//! QSPICE's coordinates, and a scene whose labels already fit is left exactly as built.

use qs_viewer::geom::Bounds;
use qs_viewer::scene::Prim;
use qs_viewer::Scene;

/// The gap kept between labels, as a fraction of the label's own height.
const GAP: f64 = 0.25;
/// How many rounds of pairwise separation to run before stopping.
const MAX_ROUNDS: usize = 64;

/// Nudges overlapping labels apart in `scene`, in place.
///
/// Only labels whose boxes overlap move, each pair separated along the axis that needs
/// the shorter push. The scene bounds are recomputed afterwards so every exporter still
/// frames the whole drawing. Arrangement is a render-time concern: neither the parsed
/// document nor the `.qsch` file is modified.
pub fn arrange_labels(scene: &mut Scene) {
    let texts = text_prims(scene);
    if texts.len() < 2 || !has_overlap(scene, &texts) {
        return;
    }
    for _ in 0..MAX_ROUNDS {
        let mut moved = false;
        for a in 0..texts.len() {
            for b in a + 1..texts.len() {
                if let Some((dx, dy)) = separation(scene, texts[a], texts[b]) {
                    shift(scene, texts[a], dx / 2.0, dy / 2.0);
                    shift(scene, texts[b], -dx / 2.0, -dy / 2.0);
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
    let mut bounds = Bounds::EMPTY;
    for p in &scene.prims {
        bounds.union(p.bbox());
    }
    scene.bounds = if bounds.is_empty() {
        Bounds::new(-500.0, -500.0, 500.0, 500.0)
    } else {
        bounds
    };
}

/// The indices of every text primitive with a box, in drawing order.
fn text_prims(scene: &Scene) -> Vec<usize> {
    scene
        .prims
        .iter()
        .enumerate()
        .filter_map(|(i, p)| match p {
            Prim::Text(t) if !t.bbox.is_empty() => Some(i),
            _ => None,
        })
        .collect()
}

/// Whether any pair of labels overlaps.
fn has_overlap(scene: &Scene, texts: &[usize]) -> bool {
    (0..texts.len())
        .any(|a| (a + 1..texts.len()).any(|b| separation(scene, texts[a], texts[b]).is_some()))
}

/// The shortest push that separates labels `a` and `b`, as the full move for `a`:
/// `None` when their boxes already clear each other. The push runs along the axis with
/// the smaller overlap, so labels move as little as possible.
fn separation(scene: &Scene, a: usize, b: usize) -> Option<(f64, f64)> {
    let (Prim::Text(x), Prim::Text(y)) = (&scene.prims[a], &scene.prims[b]) else {
        return None;
    };
    let a = x.bbox.inflate(x.bbox.height() * GAP);
    let b = y.bbox.inflate(y.bbox.height() * GAP);
    let ox = a.x1.min(b.x1) - a.x0.max(b.x0);
    let oy = a.y1.min(b.y1) - a.y0.max(b.y0);
    if ox <= 0.0 || oy <= 0.0 {
        return None;
    }
    if ox <= oy {
        let dir = if (a.x0 + a.x1) <= (b.x0 + b.x1) {
            -1.0
        } else {
            1.0
        };
        Some((dir * ox, 0.0))
    } else {
        let dir = if (a.y0 + a.y1) <= (b.y0 + b.y1) {
            -1.0
        } else {
            1.0
        };
        Some((0.0, dir * oy))
    }
}

/// Moves one label by `(dx, dy)` in scene space, transform and box together.
fn shift(scene: &mut Scene, prim: usize, dx: f64, dy: f64) {
    if let Prim::Text(t) = &mut scene.prims[prim] {
        t.xf.tx += dx;
        t.xf.ty += dy;
        t.bbox.x0 += dx;
        t.bbox.y0 += dy;
        t.bbox.x1 += dx;
        t.bbox.y1 += dy;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qs_viewer::font::TextBlock;
    use qs_viewer::geom::Affine;
    use qs_viewer::scene::TextPrim;
    use qs_viewer::theme::Rgba;
    use qs_viewer::SceneKind;

    fn text_scene(boxes: &[(f64, f64, f64, f64)]) -> Scene {
        let prims: Vec<Prim> = boxes
            .iter()
            .map(|&(x0, y0, x1, y1)| {
                Prim::Text(TextPrim {
                    xf: Affine::IDENTITY,
                    block: TextBlock::default(),
                    color: Rgba::rgba(0, 0, 0, 255),
                    bbox: Bounds::new(x0, y0, x1, y1),
                })
            })
            .collect();
        let mut bounds = Bounds::EMPTY;
        for p in &prims {
            bounds.union(p.bbox());
        }
        Scene {
            kind: SceneKind::Schematic,
            name: String::new(),
            prims,
            images: Vec::new(),
            bounds,
            background: Rgba::rgba(255, 255, 255, 255),
            warnings: Vec::new(),
        }
    }

    /// Every overlapping pair of raw label boxes, by primitive index.
    fn overlaps(scene: &Scene) -> Vec<(usize, usize)> {
        let texts = text_prims(scene);
        let mut out = Vec::new();
        for a in 0..texts.len() {
            for b in a + 1..texts.len() {
                let (Prim::Text(x), Prim::Text(y)) =
                    (&scene.prims[texts[a]], &scene.prims[texts[b]])
                else {
                    continue;
                };
                let ox = x.bbox.x1.min(y.bbox.x1) - x.bbox.x0.max(y.bbox.x0);
                let oy = x.bbox.y1.min(y.bbox.y1) - x.bbox.y0.max(y.bbox.y0);
                if ox > 0.0 && oy > 0.0 {
                    out.push((texts[a], texts[b]));
                }
            }
        }
        out
    }

    #[test]
    fn overlapping_labels_are_separated() {
        let mut scene = text_scene(&[(0.0, 0.0, 10.0, 4.0), (5.0, 1.0, 15.0, 5.0)]);
        assert_eq!(overlaps(&scene), vec![(0, 1)]);
        arrange_labels(&mut scene);
        assert!(overlaps(&scene).is_empty());
        for p in &scene.prims {
            assert!(scene.bounds.x0 <= p.bbox().x0);
            assert!(scene.bounds.y0 <= p.bbox().y0);
            assert!(scene.bounds.x1 >= p.bbox().x1);
            assert!(scene.bounds.y1 >= p.bbox().y1);
        }
    }

    #[test]
    fn labels_that_already_fit_are_untouched() {
        let mut scene = text_scene(&[(0.0, 0.0, 10.0, 4.0), (20.0, 10.0, 30.0, 14.0)]);
        let before: Vec<Bounds> = scene.prims.iter().map(|p| *p.bbox()).collect();
        arrange_labels(&mut scene);
        let after: Vec<Bounds> = scene.prims.iter().map(|p| *p.bbox()).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn arrangement_is_idempotent() {
        let mut scene = text_scene(&[
            (0.0, 0.0, 10.0, 4.0),
            (5.0, 1.0, 15.0, 5.0),
            (7.0, 2.0, 12.0, 6.0),
        ]);
        arrange_labels(&mut scene);
        let once: Vec<Bounds> = scene.prims.iter().map(|p| *p.bbox()).collect();
        arrange_labels(&mut scene);
        let twice: Vec<Bounds> = scene.prims.iter().map(|p| *p.bbox()).collect();
        assert_eq!(once, twice);
        assert!(overlaps(&scene).is_empty());
    }

    #[test]
    fn every_shipped_drawing_viewport_arranges_without_overlaps() {
        for name in super::super::names() {
            let s = super::super::Schematic::load(&name).unwrap();
            let scene = s.viewport_scene(&iced::Theme::Light);
            assert!(
                overlaps(&scene).is_empty(),
                "{name}: {:?}",
                overlaps(&scene)
            );
        }
    }

    #[test]
    fn every_shipped_drawing_arranges_without_overlaps() {
        for name in super::super::names() {
            let bytes = super::super::read(&name).unwrap();
            let doc = qs_viewer::parse::parse(&bytes).unwrap();
            let theme = super::super::qsch_theme(&iced::Theme::Light);
            let mut scene = Scene::build(&doc, &theme);
            arrange_labels(&mut scene);
            assert!(
                overlaps(&scene).is_empty(),
                "{name}: {:?}",
                overlaps(&scene)
            );
        }
    }
}
