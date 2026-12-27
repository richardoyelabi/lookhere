//! Watch small gray copies of the screen, several times a second, and note when it settles into
//! something new and where the pointer rests. No text is read here.

use crate::geometry::{Rect, union_all};

/// Frames compared per second. A message shown for half a second is still seen.
pub const SAMPLES_PER_SECOND: usize = 5;
/// Longest side of the gray copies.
pub const WATCH_EDGE: u32 = 640;

/// Pixels per cell side. Differences are judged per cell, which absorbs compression noise.
const CELL: usize = 4;
/// Mean brightness difference, 0 to 255, that counts as a changed cell.
const CHANGED: u32 = 6;
/// The largest a pointer, or a typed character, can be.
const SMALL_CELLS: usize = 4;
/// More separate small changes than this at once are content, not a pointer.
const FEW: usize = 3;
/// Unchanged samples before a new screen counts as settled.
const SETTLED: usize = 2;
/// A lone small change must last this long, so a blinking text cursor is not one.
const SMALL_SETTLED: usize = 5;
/// During endless motion, such as a playing video, look this often anyway.
const RESTLESS: usize = 3 * SAMPLES_PER_SECOND;
/// Clipy's thresholds: a pointer rests if it stays within 28 of 1280 px for 0.9 s.
const REST_SAMPLES: usize = SAMPLES_PER_SECOND * 9 / 10 + 1;
const REST_RADIUS: f32 = 28.0 / 1280.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// A screen that held still. Positions are in pixels of the full-size video.
#[derive(Clone, Debug)]
pub struct State {
    pub at: usize,
    /// The sample to take the picture from, once everything has settled.
    pub shot: usize,
    pub regions: Vec<Rect>,
    /// How much of the screen changed, 0 to 1.
    pub share: f32,
    pub same_as: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rest {
    pub from: usize,
    pub to: usize,
    pub at: (f32, f32),
}

#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub samples: usize,
    pub states: Vec<State>,
    pub rests: Vec<Rest>,
}

type Point = (f32, f32);

struct Seen {
    frame: Gray,
    pointer: Option<Point>,
}

pub struct Watcher {
    factor: f32,
    found: Changes,
    seen: Vec<Seen>,
    previous: Option<Gray>,
    pointer: Option<Point>,
    rest: Option<(usize, Point)>,
    still: usize,
    quiet: usize,
    restless_since: Option<usize>,
}

impl Watcher {
    /// `factor` is how many video pixels one gray pixel stands for.
    pub fn new(factor: f32) -> Self {
        Self {
            factor,
            found: Changes::default(),
            seen: Vec::new(),
            previous: None,
            pointer: None,
            rest: None,
            still: 0,
            quiet: 0,
            restless_since: None,
        }
    }

    pub fn push(&mut self, frame: Gray) {
        let now = self.found.samples;
        self.found.samples += 1;
        let Some(previous) = self.previous.take() else {
            let whole = Rect::new(0.0, 0.0, frame.width as f32, frame.height as f32);
            self.found.states.push(State {
                at: 0,
                shot: 0,
                regions: vec![whole.scale(self.factor)],
                share: 1.0,
                same_as: None,
            });
            self.seen.push(Seen { frame: frame.clone(), pointer: None });
            self.previous = Some(frame);
            return;
        };

        let step = changed_regions(&previous, &frame);
        self.follow_pointer(&step, &previous, &frame, now);
        let content = without_pointer(step, &[self.pointer]);
        if is_large(&content) {
            self.restless_since.get_or_insert(now);
            self.still = 0;
        } else {
            self.still += 1;
        }
        self.quiet = if content.is_empty() { self.quiet + 1 } else { 0 };
        self.consider_state(&frame, now);
        self.previous = Some(frame);
    }

    fn consider_state(&mut self, frame: &Gray, now: usize) {
        let last = self.seen.last().expect("the first frame is always a state");
        let new = without_pointer(
            changed_regions(&last.frame, frame),
            &[self.pointer, last.pointer],
        );
        let settled = if is_large(&new) {
            self.still >= SETTLED
        } else {
            !new.is_empty() && self.quiet >= SMALL_SETTLED
        };
        let restless = self.restless_since.is_some_and(|since| now - since >= RESTLESS);
        if self.still >= SETTLED {
            self.restless_since = None;
        }
        if new.is_empty() || !(settled || restless) {
            return;
        }
        if restless && !settled {
            self.restless_since = Some(now);
        }
        let same_as = self.seen.iter().position(|seen| {
            without_pointer(
                changed_regions(&seen.frame, frame),
                &[self.pointer, seen.pointer],
            )
            .is_empty()
        });
        let unchanged = if is_large(&new) { self.still } else { self.quiet };
        let screen = (frame.width * frame.height) as f32;
        self.found.states.push(State {
            at: if settled { now - unchanged } else { now },
            shot: now,
            share: union_all(&new).map_or(0.0, |all| all.area() / screen),
            regions: new.iter().map(|region| region.scale(self.factor)).collect(),
            same_as,
        });
        self.seen.push(Seen { frame: frame.clone(), pointer: self.pointer });
    }

    /// The pointer moved if a small thing appeared in one place as another went from where the
    /// pointer was. Typing and blinking change only one place.
    fn follow_pointer(&mut self, step: &[Rect], before: &Gray, after: &Gray, now: usize) {
        let gain = |region: &Rect| detail(after, region) - detail(before, region);
        // In a busier step, anything small could be mistaken for the pointer.
        if step.len() > FEW {
            return;
        }
        let known = self.pointer.and_then(|at| step.iter().find(|region| near(region, at)));
        let left_from = known.copied().or_else(|| {
            // Lost track of it: only two small marks of the same size are surely the pointer.
            let [a, b] = step else { return None };
            let (a, b) = (mark(before, after, a), mark(before, after, b));
            let alike = (a.width() - b.width()).abs().max((a.height() - b.height()).abs()) <= 2.0;
            step.iter()
                .filter(|_| alike)
                .filter(|region| is_small(region) && gain(region) < 0.0)
                .min_by(|a, b| gain(a).total_cmp(&gain(b)))
                .copied()
        });
        let Some(left_from) = left_from else { return };
        let small: Vec<&Rect> = step.iter().filter(|region| is_small(region)).collect();
        let others: Vec<&Rect> =
            small.iter().copied().filter(|region| **region != left_from).collect();
        let arrived = match others[..] {
            // On a dark button a pointer adds no detail, but nothing else can have arrived.
            [only] => Some(only),
            _ => others
                .into_iter()
                .filter(|region| gain(region) > 0.0)
                .max_by(|a, b| gain(a).total_cmp(&gain(b))),
        };
        // Typing under the pointer while something else changes can look like a move.
        let left_plain = gain(&left_from) < 0.0;
        let came_with_detail = arrived.is_some_and(|region| gain(region) > 0.0);
        let sure = if step.len() > 2 { left_plain && came_with_detail } else { left_plain || came_with_detail };
        let to = match arrived.filter(|_| sure) {
            Some(region) => tip(before, after, region),
            // A slow move leaves one small smear that covers both places.
            None if known.is_some() && step.len() == 1 && is_small(&left_from) => left_from.center(),
            _ => return,
        };
        if known.is_none() {
            // It was lost until now, so the last screen holds it where it has just left.
            let from = Some(tip(before, after, &left_from));
            let last = self.seen.len() - 1;
            for (index, seen) in self.seen.iter_mut().enumerate() {
                if index == last || seen.pointer.is_none() {
                    seen.pointer = from;
                }
            }
        }
        self.pointer = Some(to);
        let radius = REST_RADIUS * after.width.max(after.height) as f32;
        let stayed = self
            .rest
            .is_some_and(|(_, (x, y))| (x - to.0).hypot(y - to.1) <= radius);
        if !stayed {
            self.end_rest(now);
            self.rest = Some((now, to));
        }
    }

    fn end_rest(&mut self, now: usize) {
        if let Some((from, (x, y))) = self.rest.take()
            && now - from >= REST_SAMPLES
        {
            let at = (x * self.factor, y * self.factor);
            self.found.rests.push(Rest { from, to: now, at });
        }
    }

    pub fn finish(mut self) -> Changes {
        self.end_rest(self.found.samples);
        self.found
    }
}

fn is_small(region: &Rect) -> bool {
    region.width().max(region.height()) <= (SMALL_CELLS * CELL) as f32
}

fn is_large(regions: &[Rect]) -> bool {
    regions.len() > FEW || regions.iter().any(|region| !is_small(region))
}

fn near(region: &Rect, (x, y): Point) -> bool {
    region.distance((x, y)) <= CELL as f32
}

fn without_pointer(regions: Vec<Rect>, pointers: &[Option<Point>]) -> Vec<Rect> {
    let at_pointer = |region: &Rect| pointers.iter().flatten().any(|pointer| near(region, *pointer));
    regions
        .into_iter()
        .filter(|region| !(is_small(region) && at_pointer(region)))
        .collect()
}

/// Bounding boxes of touching changed cells.
fn changed_regions(before: &Gray, after: &Gray) -> Vec<Rect> {
    let (columns, rows) = (after.width.div_ceil(CELL), after.height.div_ceil(CELL));
    let mut difference = vec![0u32; columns * rows];
    for (y, (old, new)) in before
        .pixels
        .chunks(after.width)
        .zip(after.pixels.chunks(after.width))
        .enumerate()
    {
        let row = &mut difference[y / CELL * columns..][..columns];
        for (x, (a, b)) in old.iter().zip(new).enumerate() {
            row[x / CELL] += u32::from(a.abs_diff(*b));
        }
    }
    let limit = CHANGED * (CELL * CELL) as u32;
    let mut changed: Vec<bool> = difference.iter().map(|total| *total >= limit).collect();
    let mut regions = Vec::new();
    for start in 0..changed.len() {
        if !std::mem::take(&mut changed[start]) {
            continue;
        }
        let (mut left, mut top, mut right, mut bottom) = (columns, rows, 0, 0);
        let mut queue = vec![start];
        while let Some(cell) = queue.pop() {
            let (x, y) = (cell % columns, cell / columns);
            (left, top) = (left.min(x), top.min(y));
            (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
            for ny in y.saturating_sub(1)..(y + 2).min(rows) {
                for nx in x.saturating_sub(1)..(x + 2).min(columns) {
                    if std::mem::take(&mut changed[ny * columns + nx]) {
                        queue.push(ny * columns + nx);
                    }
                }
            }
        }
        let edges = [left, top, right, bottom].map(|edge| (edge * CELL) as f32);
        regions.push(Rect::new(
            edges[0],
            edges[1],
            edges[2].min(after.width as f32),
            edges[3].min(after.height as f32),
        ));
    }
    regions
}

fn pixels_in(frame: &Gray, region: &Rect) -> impl Iterator<Item = (usize, usize)> {
    let right = (region.right as usize).min(frame.width - 1);
    let bottom = (region.bottom as usize).min(frame.height - 1);
    let left = region.left as usize;
    (region.top as usize..bottom).flat_map(move |y| (left..right).map(move |x| (x, y)))
}

/// How busy a patch looks. Drawing a pointer on it adds edges.
fn detail(frame: &Gray, region: &Rect) -> f32 {
    pixels_in(frame, region)
        .map(|(x, y)| {
            let at = y * frame.width + x;
            let here = frame.pixels[at];
            f32::from(here.abs_diff(frame.pixels[at + 1]))
                + f32::from(here.abs_diff(frame.pixels[at + frame.width]))
        })
        .sum()
}

/// The clearly changed pixels in a region.
fn mark(before: &Gray, after: &Gray, region: &Rect) -> Rect {
    pixels_in(after, region)
        .filter(|(x, y)| {
            let at = y * after.width + x;
            before.pixels[at].abs_diff(after.pixels[at]) > 40
        })
        .map(|(x, y)| Rect::new(x as f32, y as f32, x as f32 + 1.0, y as f32 + 1.0))
        .reduce(|all, pixel| all.union(&pixel))
        .unwrap_or(*region)
}

/// An arrow points with its top left corner.
fn tip(before: &Gray, after: &Gray, region: &Rect) -> Point {
    let mark = mark(before, after, region);
    (mark.left + 1.0, mark.top + 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Screen {
        base: Gray,
    }

    impl Screen {
        fn blank() -> Self {
            Self { base: Gray { width: 320, height: 200, pixels: vec![240; 320 * 200] } }
        }

        fn with_box(&self, x: usize, y: usize, width: usize, height: usize) -> Self {
            let mut base = self.base.clone();
            for row in y..y + height {
                base.pixels[row * 320 + x..][..width].fill(90);
            }
            Self { base }
        }

        fn pointer(&self, x: usize, y: usize) -> Gray {
            self.with_box(x, y, 5, 6).base
        }
    }

    fn watch(frames: impl IntoIterator<Item = (Gray, usize)>) -> Changes {
        let mut watcher = Watcher::new(2.0);
        for (frame, count) in frames {
            for _ in 0..count {
                watcher.push(frame.clone());
            }
        }
        watcher.finish()
    }

    #[test]
    fn a_still_screen_is_one_state() {
        let changes = watch([(Screen::blank().base, 20)]);
        assert_eq!(changes.states.len(), 1);
        assert_eq!(changes.samples, 20);
    }

    #[test]
    fn a_message_and_its_leaving_are_two_states_and_the_second_matches_the_first() {
        let blank = Screen::blank();
        let message = blank.with_box(100, 100, 80, 20);
        let changes = watch([(blank.base.clone(), 10), (message.base, 6), (blank.base, 10)]);
        let found: Vec<_> = changes.states.iter().map(|s| (s.at, s.same_as)).collect();
        assert_eq!(found, [(0, None), (10, None), (16, Some(0))]);
        assert_eq!(changes.states[1].regions, [Rect::new(200.0, 200.0, 360.0, 240.0)]);
        assert!((changes.states[1].share - 0.025).abs() < 0.001);
    }

    #[test]
    fn moving_the_pointer_is_not_a_new_state_but_its_rest_is_noted() {
        let blank = Screen::blank();
        let changes = watch([
            (blank.pointer(20, 20), 10),
            (blank.pointer(60, 40), 1),
            (blank.pointer(120, 80), 1),
            (blank.pointer(200, 100), 12),
        ]);
        assert_eq!(changes.states.len(), 1);
        assert_eq!(changes.rests.len(), 1);
        let rest = &changes.rests[0];
        assert_eq!((rest.from, rest.to), (12, 24));
        assert!((rest.at.0 - 402.0).abs() < 8.0 && (rest.at.1 - 202.0).abs() < 8.0, "{rest:?}");
    }

    #[test]
    fn a_pointer_that_moves_as_the_screen_changes_is_still_followed() {
        let blank = Screen::blank();
        let dialog = blank.with_box(20, 120, 90, 40);
        let changes = watch([
            (blank.pointer(20, 20), 5),
            (blank.pointer(60, 40), 8),
            (dialog.pointer(200, 60), 8),
        ]);
        assert_eq!(changes.states.len(), 2);
        assert_eq!(changes.states[1].regions.len(), 1);
        assert_eq!(changes.rests.last().unwrap().from, 13);
    }

    #[test]
    fn a_pointer_that_moved_during_a_big_change_is_found_again() {
        let blank = Screen::blank();
        let page = (0..5).fold(Screen::blank(), |page, row| page.with_box(20, 20 + row * 30, 90, 9));
        let changes = watch([
            (blank.pointer(200, 20), 5),
            (blank.pointer(230, 40), 8),
            (page.pointer(250, 90), 8),
            (page.pointer(280, 150), 8),
        ]);
        assert_eq!(changes.states.len(), 2);
        assert_eq!(changes.rests.last().unwrap().from, 21);
    }

    #[test]
    fn a_pointer_is_followed_onto_something_as_dark_as_itself() {
        let button = Screen::blank().with_box(150, 80, 100, 40);
        let mut over = button.base.clone();
        for row in 95..101 {
            over.pixels[row * 320 + 200..][..5].fill(60);
        }
        let changes = watch([
            (button.pointer(20, 20), 5),
            (button.pointer(60, 40), 8),
            (over, 10),
        ]);
        assert_eq!(changes.states.len(), 1);
        assert_eq!(changes.rests.len(), 2);
    }

    #[test]
    fn typing_while_a_mark_appears_elsewhere_is_not_the_pointer() {
        let word = Screen::blank().with_box(100, 100, 12, 5);
        let retyped = Screen::blank().with_box(100, 100, 6, 5).with_box(30, 4, 2, 2);
        let changes = watch([(word.base, 8), (retyped.base, 12)]);
        assert!(changes.rests.is_empty());
    }

    #[test]
    fn a_blinking_text_cursor_is_ignored_but_a_lasting_small_change_is_not() {
        let blank = Screen::blank();
        let caret = blank.with_box(50, 50, 2, 8);
        let mut frames = Vec::new();
        for _ in 0..6 {
            frames.push((blank.base.clone(), 3));
            frames.push((caret.base.clone(), 3));
        }
        assert_eq!(watch(frames).states.len(), 1);
        assert_eq!(watch([(blank.base, 5), (caret.base, 10)]).states.len(), 2);
    }

    #[test]
    fn endless_motion_is_looked_at_every_few_seconds() {
        let blank = Screen::blank();
        let frames = (0..60).map(|step| (blank.with_box(step * 4, 20, 60, 60).base, 1));
        let states = watch(frames).states.len();
        assert!((3..=6).contains(&states), "{states}");
    }

    #[test]
    fn compression_noise_is_not_a_change() {
        let blank = Screen::blank();
        let mut noisy = blank.base.clone();
        for (index, pixel) in noisy.pixels.iter_mut().enumerate() {
            *pixel += (index % 5) as u8;
        }
        assert_eq!(watch([(blank.base, 5), (noisy, 10)]).states.len(), 1);
    }
}
