//! Turn screen changes, pointer rests and speech into one-line facts, and score each by how likely
//! an agent is to need it. Lines say what was seen, never what it might mean.

use std::sync::LazyLock;

use regex::Regex;

use crate::changes::SAMPLES_PER_SECOND;
use crate::geometry::{Rect, union_all};
use crate::screen_text::TextLine;
use crate::speech::Said;
use crate::take::Highlight;

/// A screen that held still, with its text.
#[derive(Clone, Debug)]
pub struct Scene {
    pub at_ms: u64,
    pub shot: usize,
    pub lines: Vec<TextLine>,
    pub regions: Vec<Rect>,
    pub share: f32,
    pub same_as: Option<usize>,
}

/// The pointer stayed in one place.
#[derive(Clone, Debug)]
pub struct Pause {
    pub from_ms: u64,
    pub to_ms: u64,
    pub shot: usize,
    pub at: (f32, f32),
}

pub struct Recording<'a> {
    pub scenes: &'a [Scene],
    pub pauses: &'a [Pause],
    pub highlights: &'a [Highlight],
    pub narration: &'a [Said],
    pub duration_ms: u64,
    pub width: f32,
    pub height: f32,
    /// Video pixels per interface pixel, such as 2 on a high-density laptop screen.
    pub scale: f32,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub at_ms: u64,
    pub shot: usize,
    pub line: String,
    pub score: f32,
    /// The part of the screen worth a small picture, in video pixels.
    pub look: Option<Rect>,
    /// Milliseconds of speech over this screen, if a picture of all of it would help.
    pub spoken_over: Option<u64>,
    /// Whether the line says nothing useful unless a picture comes with it.
    pub needs_screen: bool,
    /// Whether the screen became something else, which is a natural place for a new section.
    pub new_screen: bool,
}

/// Candidates scoring less than this are counted but never listed.
pub const WORTH_A_LINE: f32 = 1.0;

/// Someone chose to highlight it, so it outranks anything noticed.
const HIGHLIGHTED: f32 = 10.0;

/// Changes to more of the screen than this, with mostly different text, are a new screen.
const NEW_SCREEN: f32 = 0.2;
/// Changes to more of the screen than this may need a picture of all of it.
const LARGE: f32 = 0.4;
const LONGEST_LINE: usize = 200;
const LONGEST_QUOTE: usize = 110;
const MOST_QUOTES: usize = 3;
/// More moved or altered texts than this at once is a list rearranging itself.
const REFLOW: usize = 8;
/// Compressed videos start blurry and sharpen, which is not the screen changing.
const SHARPENING_MS: u64 = 3_000;
const BRIEF_MS: u64 = 10_000;
/// Speech this close to a change is taken to be about it.
const NEARBY_MS: u64 = 2_000;

/// Text height, box included, of ordinary interface text at one pixel per interface pixel.
const USUAL_TEXT_HEIGHT: f32 = 24.0;

/// Guess the screen's density from how tall its text is. The video does not say.
pub fn guess_scale<'a>(lines: impl IntoIterator<Item = &'a TextLine>) -> f32 {
    let mut heights: Vec<f32> = lines.into_iter().map(|line| line.rect.height()).collect();
    if heights.is_empty() {
        return 1.0;
    }
    heights.sort_by(f32::total_cmp);
    (heights[heights.len() / 2] / USUAL_TEXT_HEIGHT).clamp(1.0, 4.0)
}

fn letters(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// A single letter is usually the pointer or an icon misread.
fn is_readable(line: &TextLine) -> bool {
    letters(&line.text).chars().count() >= 2 && !is_clock(&line.text)
}

fn shift(a: &TextLine, b: &TextLine) -> f32 {
    (a.rect.left - b.rect.left).abs().max((a.rect.top - b.rect.top).abs())
}

fn same_words(a: &TextLine, b: &TextLine) -> bool {
    letters(&a.text) == letters(&b.text)
}

/// The same length with a letter or two different is a misreading. Digits are never assumed wrong.
fn is_misread(a: &TextLine, b: &TextLine) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.text.chars().collect(), b.text.chars().collect());
    let different: Vec<_> = a.iter().zip(&b).filter(|(a, b)| a != b).collect();
    a.len() == b.len()
        && different.len() <= if a.len() < 8 { 1 } else { 2 }
        && !different.iter().any(|(a, b)| a.is_numeric() || b.is_numeric())
}

fn is_clock(text: &str) -> bool {
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(\d{1,2}[:.]\d{2}|(\p{L}{2,9}[.,]* )?(\p{L}{3,9}\.? \d{1,2}|\d{1,2}\.? \p{L}{3,9})[.,]* \d{1,2}:\d{2})( ?[ap]m)?$").expect("valid pattern")
    });
    CLOCK.is_match(text.trim())
}

fn quote(text: &str) -> String {
    // A link in screen text must not look like one of ours.
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ").replace("](", "] (");
    format!("\"{}\"", clip(&text, LONGEST_QUOTE))
}

fn clip(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.into();
    }
    text.chars().take(most - 1).collect::<String>().trim_end().to_string() + "…"
}

pub fn clock(ms: u64) -> String {
    let seconds = ms / 1000;
    if seconds >= 3600 {
        format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

fn span(ms: u64) -> String {
    if ms < BRIEF_MS && !ms.is_multiple_of(1000) {
        format!("{:.1} s", ms as f64 / 1000.0)
    } else {
        format!("{} s", ms / 1000)
    }
}

/// How the text of two screens differs, looking only where pixels changed.
#[derive(Debug, Default)]
struct Difference<'a> {
    appeared: Vec<&'a TextLine>,
    gone: Vec<&'a TextLine>,
    became: Vec<(&'a TextLine, &'a TextLine)>,
    moved: Vec<(&'a TextLine, &'a TextLine)>,
}

impl<'a> Difference<'a> {
    fn between(before: &'a Scene, after: &'a Scene, scale: f32) -> Self {
        let changed = |line: &TextLine| after.regions.iter().any(|r| r.overlap(&line.rect) > 0.0);
        let mut old: Vec<&TextLine> =
            before.lines.iter().filter(|line| is_readable(line)).collect();
        let mut new: Vec<&TextLine> = after.lines.iter().filter(|line| is_readable(line)).collect();
        let mut pair_off = |alike: &dyn Fn(&TextLine, &TextLine) -> bool| {
            let mut pairs = Vec::new();
            new.retain(|line| match old.iter().position(|other| alike(other, line)) {
                Some(index) => {
                    pairs.push((old.remove(index), *line));
                    false
                }
                None => true,
            });
            pairs
        };
        pair_off(&|a, b| (same_words(a, b) || is_misread(a, b)) && shift(a, b) < 6.0 * scale);
        // Reading can differ slightly between frames. Only changed pixels mean changed text.
        pair_off(&|a, b| a.rect.overlap(&b.rect) > 0.0 && !changed(b));
        // Something on top hides the start of a line, or stops hiding it.
        pair_off(&|a, b| {
            let (a_text, b_text) = (letters(&a.text), letters(&b.text));
            a.rect.overlap(&b.rect) > 0.0
                && (a_text.ends_with(&b_text) || b_text.ends_with(&a_text))
        });
        let moved = pair_off(&|a, b| same_words(a, b) && letters(&a.text).chars().count() > 2);
        // Something on top hides the end of a line, so what was there is gone.
        let covered = pair_off(&|a, b| {
            a.rect.overlap(&b.rect) > 0.0 && letters(&a.text).starts_with(&letters(&b.text))
        });
        let became = pair_off(&|a, b| a.rect.overlap(&b.rect) > 0.0 && shift(a, b) < 6.0 * scale);
        new.retain(|line| changed(line));
        old.extend(covered.iter().map(|(before, _)| *before));
        old.retain(|line| changed(line));
        Self { appeared: new, gone: old, became, moved }
    }

    fn scrolled(&self, scale: f32) -> bool {
        // Scrolling goes one way at a time. Text that moved both ways is on another screen.
        let steps: Vec<(f32, f32)> = self
            .moved
            .iter()
            .map(|(a, b)| (b.rect.left - a.rect.left, b.rect.top - a.rect.top))
            .filter(|(x, y)| x.abs().min(y.abs()) < 4.0 * scale)
            .collect();
        let together = |step: &(f32, f32)| {
            steps
                .iter()
                .filter(|other| (step.0 - other.0).hypot(step.1 - other.1) < 4.0 * scale)
                .count()
        };
        let most = steps.iter().map(together).max().unwrap_or(0);
        most >= 4 && 2 * most >= self.appeared.len().max(self.moved.len())
    }
}

/// Join wrapped sentences, in reading order. Short lines are more likely menus and tables.
fn blocks(lines: &[&TextLine], scale: f32) -> Vec<(String, Rect)> {
    let mut found: Vec<(String, Rect, Rect)> = Vec::new();
    for line in lines {
        let under = found.iter_mut().find(|(text, _, last)| {
            (last.left - line.rect.left).abs() < 8.0 * scale
                && line.rect.top >= last.top
                && line.rect.top - last.bottom < 0.25 * line.rect.height()
                && text.split_whitespace().count() > 2
        });
        match under {
            Some((text, whole, last)) => {
                if !text.ends_with('-') {
                    text.push(' ');
                }
                text.push_str(&line.text);
                *whole = whole.union(&line.rect);
                *last = line.rect;
            }
            None => found.push((line.text.clone(), line.rect, line.rect)),
        }
    }
    found.into_iter().map(|(text, whole, _)| (text, whole)).collect()
}

fn list(blocks: &[(String, Rect)], most: usize) -> String {
    let shown: Vec<String> = blocks.iter().take(most).map(|(text, _)| quote(text)).collect();
    let more = blocks.len().saturating_sub(most);
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    shown.join(", ") + &more
}

/// How large text is. Box heights vary too much to tell a heading from a table cell.
fn letter_width(line: &TextLine) -> f32 {
    let margins = 0.5 * line.rect.height();
    (line.rect.width() - margins) / line.text.chars().count().max(1) as f32
}

/// What a person would call a screen: its largest text, and its title bar or address.
fn name_screen(lines: &[&TextLine], height: f32) -> Option<String> {
    let bar = height * 0.06;
    let title = lines
        .iter()
        .filter(|line| line.rect.center().1 < bar && letters(&line.text).chars().count() >= 6)
        .filter(|line| !is_clock(&line.text))
        .max_by_key(|line| line.text.chars().count());
    let large = |line: &&&TextLine| {
        let named = line.text.chars().filter(|c| c.is_alphabetic()).count() >= 3;
        line.rect.center().1 >= bar && named && letters(&line.text).chars().count() >= 4
    };
    let largest = lines.iter().filter(large).map(|line| letter_width(line)).fold(0.0, f32::max);
    let heading = lines.iter().filter(large).find(|line| letter_width(line) > 0.85 * largest);
    match (heading, title) {
        (Some(heading), Some(title)) => {
            Some(format!("{} in {}", quote(&heading.text), quote(&title.text)))
        }
        (Some(only), None) | (None, Some(only)) => Some(quote(&only.text)),
        (None, None) => None,
    }
}

struct Fact {
    line: String,
    score: f32,
    look: Option<Rect>,
    new_screen: bool,
    /// Set for typing and dragging, where only the last of a run matters.
    ongoing: Option<Ongoing>,
}

struct Ongoing {
    /// The words before it all started.
    from: Option<String>,
    place: Rect,
    moved: Option<String>,
}

impl Recording<'_> {
    pub fn candidates(&self) -> Vec<Candidate> {
        let mut facts: Vec<(usize, Fact)> = Vec::new();
        for index in 0..self.scenes.len() {
            let before = facts.pop_if(|(last, _)| *last + 1 == index);
            let fact = self.fact(index, before.as_ref().map(|(_, fact)| fact));
            let continues = before.as_ref().is_some_and(|(_, last)| self.continues(last, &fact));
            if let Some(before) = before.filter(|_| !continues) {
                facts.push(before);
            }
            facts.push((index, fact));
        }
        let new_screens: Vec<u64> = facts
            .iter()
            .filter(|(_, fact)| fact.new_screen)
            .map(|(index, _)| self.scenes[*index].at_ms)
            .collect();
        let until = |from: u64| {
            new_screens.iter().copied().find(|at| *at > from).unwrap_or(self.duration_ms)
        };
        let mut found: Vec<Candidate> = facts
            .into_iter()
            .map(|(index, fact)| {
                let scene = &self.scenes[index];
                let at_ms = scene.at_ms;
                let nearby = self.spoken(at_ms.saturating_sub(NEARBY_MS), at_ms + NEARBY_MS) > 0;
                Candidate {
                    at_ms,
                    shot: scene.shot,
                    line: clip(&(self.pointer_note(index) + &fact.line), LONGEST_LINE),
                    score: fact.score + if nearby && fact.score > WORTH_A_LINE { 1.0 } else { 0.0 },
                    look: fact.look,
                    spoken_over: (fact.new_screen || scene.share > LARGE)
                        .then(|| self.spoken(at_ms, until(at_ms))),
                    needs_screen: false,
                    new_screen: fact.new_screen,
                }
            })
            .collect();
        found.extend(self.highlights.iter().map(|highlight| self.highlighted(highlight)));
        found.extend(self.pointing(&found));
        found.extend(self.spoken_without_change(&found));
        found.sort_by_key(|candidate| candidate.at_ms);
        found
    }

    fn continues(&self, last: &Fact, next: &Fact) -> bool {
        match (&last.ongoing, &next.ongoing) {
            (Some(a), Some(b)) => match (&a.moved, &b.moved) {
                (Some(a), Some(b)) => a == b,
                (None, None) => a.place.same_row(&b.place) && a.place.overlap(&b.place) > 0.0,
                _ => false,
            },
            _ => false,
        }
    }

    fn fact(&self, index: usize, last: Option<&Fact>) -> Fact {
        let scene = &self.scenes[index];
        let everything: Vec<&TextLine> = scene.lines.iter().collect();
        let plain = |line: String, score: f32| Fact {
            line,
            score,
            look: None,
            new_screen: false,
            ongoing: None,
        };
        if index == 0 {
            let name = name_screen(&everything, self.height);
            let line = name.map_or("recording starts".into(), |name| format!("starts on {name}"));
            return Fact { new_screen: true, ..plain(line, 2.0) };
        }
        let before = &self.scenes[index - 1];
        let difference = Difference::between(before, scene, self.scale);
        let mostly_new = 2 * (difference.appeared.len() + difference.became.len())
            > scene.lines.len()
            || 2 * (difference.gone.len() + difference.became.len()) > before.lines.len();
        let (name, old_name) = (
            name_screen(&everything, self.height),
            name_screen(&before.lines.iter().collect::<Vec<_>>(), self.height),
        );
        let new_screen = scene.share > NEW_SCREEN && mostly_new && name != old_name;
        if let Some(earlier) = scene.same_as {
            let line = format!("back to the screen from {}", clock(self.scenes[earlier].at_ms));
            // Something closing is not worth a line. Going back to another screen may be.
            return Fact { new_screen, ..plain(line, if new_screen { 1.0 } else { 0.5 }) };
        }
        if difference.scrolled(self.scale) {
            return plain("scrolled".into(), 0.4);
        }
        if new_screen {
            let became = difference.became.iter().map(|(_, after)| *after);
            let fresh: Vec<&TextLine> = difference.appeared.iter().copied().chain(became).collect();
            let name = name_screen(&fresh, self.height).or(name);
            let line = name.map_or("screen changed".into(), |name| format!("screen became {name}"));
            return Fact { new_screen: true, ..plain(line, 2.5) };
        }
        self.small_change(index, &difference, last)
    }

    fn small_change(&self, index: usize, difference: &Difference, last: Option<&Fact>) -> Fact {
        let scene = &self.scenes[index];
        let seen_before = |line: &TextLine| {
            let mut earlier = self.scenes[..index].iter().flat_map(|scene| &scene.lines);
            earlier.any(|old| same_words(old, line) && shift(old, line) < 6.0 * self.scale)
        };
        let (again, new): (Vec<&TextLine>, Vec<&TextLine>) =
            difference.appeared.iter().partition(|line| seen_before(line));
        // When something closes, what was behind it comes back. That is not news.
        let uncovered = !difference.gone.is_empty() || !new.is_empty();
        let appeared = blocks(if uncovered { &new } else { &again }, self.scale);

        // When a list is filtered or sorted, quoting every row would say very little.
        let reflowed = difference.moved.len() + difference.became.len() > REFLOW;
        let quotes = if reflowed { 1 } else { MOST_QUOTES };
        let grew = |(before, after): &&(&TextLine, &TextLine)| {
            letters(&after.text).starts_with(&letters(&before.text))
        };
        // A line that is whole again after something covered its end is not news either.
        let (_, became): (Vec<_>, Vec<_>) = difference
            .became
            .iter()
            .partition(|pair| grew(pair) && seen_before(pair.1) && !difference.gone.is_empty());
        let altered = became.len();
        let became: Vec<_> =
            became.into_iter().filter(|pair| !reflowed || grew(pair)).take(quotes).collect();

        let mut parts = Vec::new();
        let mut places: Vec<Rect> = Vec::new();
        let mut score: f32 = 0.5;
        let mut ongoing = None;
        if let [(_, after)] = difference.moved[..] {
            parts.push(format!("{} moved", quote(&after.text)));
            places.push(after.rect.grow(20.0 * self.scale));
            score = 2.0;
            let place = after.rect;
            ongoing = Some(Ongoing { from: None, place, moved: Some(after.text.clone()) });
        }
        for (before, after) in &became {
            let mut from = before.text.clone();
            if difference.became.len() == 1 && parts.is_empty() {
                let started = last
                    .and_then(|fact| fact.ongoing.as_ref())
                    .filter(|typing| typing.place.overlap(&after.rect) > 0.0)
                    .and_then(|typing| typing.from.clone());
                from = started.unwrap_or(from);
                ongoing =
                    Some(Ongoing { from: Some(from.clone()), place: after.rect, moved: None });
            }
            parts.push(format!("{} became {}", quote(&from), quote(&after.text)));
            places.push(after.rect);
            score = score.max(2.0);
        }
        if !appeared.is_empty() && (!reflowed || became.is_empty()) {
            let shown_for = self.shown_for(index, &appeared);
            let brief = shown_for.map(|ms| format!(" for {}", span(ms))).unwrap_or_default();
            let repeat = if uncovered { "" } else { " again" };
            parts.push(format!("{} appeared{repeat}{brief}", list(&appeared, quotes)));
            places.extend(appeared.iter().map(|(_, place)| *place));
            score = score.max(if shown_for.is_some() { 3.5 } else { 3.0 });
        }
        let others = if difference.moved.len() > 1 { difference.moved.len() } else { 0 } + altered
            - became.len();
        if others > 0 {
            let texts = if others == 1 { "text" } else { "texts" };
            parts.push(format!("{others} other {texts} moved or changed"));
            score = score.max(1.5);
        }
        let explained = !appeared.is_empty() || (reflowed && !became.is_empty());
        if !difference.gone.is_empty() && (!explained || difference.moved.len() == 1) {
            parts.push(format!(
                "{} disappeared",
                list(&blocks(&difference.gone, self.scale), quotes)
            ));
        }
        if parts.is_empty() {
            let place = union_all(&scene.regions).unwrap_or_default();
            let near = self.text_near(scene, place.center(), 200.0);
            let near = near.map(|line| format!(" near {}", quote(&line.text))).unwrap_or_default();
            parts.push(format!("picture changed{near}"));
            score = if scene.at_ms < SHARPENING_MS { 0.5 } else { WORTH_A_LINE };
        }
        // Only typing or dragging on its own carries on into the next change.
        let ongoing = ongoing.filter(|_| appeared.is_empty() && others == 0);
        Fact {
            line: parts.join("; "),
            score,
            look: self.changed_area(scene, &places).filter(|_| score >= WORTH_A_LINE),
            new_screen: false,
            ongoing,
        }
    }

    /// How long new text stayed, if it soon went away.
    fn shown_for(&self, index: usize, appeared: &[(String, Rect)]) -> Option<u64> {
        let next = self.scenes.get(index + 1)?;
        let stays = appeared.iter().any(|(text, place)| {
            next.lines
                .iter()
                .any(|line| place.overlap(&line.rect) > 0.0 && text.contains(&line.text))
        });
        let shown = next.at_ms - self.scenes[index].at_ms;
        (!stays && shown < BRIEF_MS).then_some(shown)
    }

    /// Where to look: the text that matters with the box it came in, such as a dialog, or
    /// everything that changed if no text did.
    fn changed_area(&self, scene: &Scene, places: &[Rect]) -> Option<Rect> {
        let most = WIDEST_LOOK * self.scale;
        // The most important come first. Leave out any too far from them for one picture.
        let text = places.iter().copied().reduce(|area, place| {
            let both = area.union(&place);
            if both.width() <= most && both.height() <= 0.6 * most { both } else { area }
        });
        let Some(text) = text else { return union_all(&scene.regions) };
        let boxes = scene.regions.iter().filter(|region| {
            region.overlap(&text) > 0.0 && region.width().max(region.height()) <= most
        });
        Some(boxes.fold(text, |area, region| area.union(region)))
    }

    fn text_near<'s>(&self, scene: &'s Scene, at: (f32, f32), within: f32) -> Option<&'s TextLine> {
        scene
            .lines
            .iter()
            .filter(|line| is_readable(line))
            .map(|line| (line.rect.distance(at), line))
            .filter(|(distance, _)| *distance <= within * self.scale)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, line)| line)
    }

    /// What the pointer was on just before a change. It may be what caused it, so say so.
    fn pointer_note(&self, index: usize) -> String {
        let Some(before) = index.checked_sub(1).map(|index| &self.scenes[index]) else {
            return String::new();
        };
        let at = self.scenes[index].at_ms;
        self.pauses
            .iter()
            .rfind(|pause| pause.from_ms <= at && pause.to_ms + 1500 >= at)
            .and_then(|pause| self.text_near(before, pause.at, 12.0))
            .map(|line| format!("pointer on {}; ", quote(&line.text)))
            .unwrap_or_default()
    }

    /// Milliseconds of speech between two times.
    fn spoken(&self, from: u64, to: u64) -> u64 {
        self.narration
            .iter()
            .map(|said| said.to_ms.min(to).saturating_sub(said.from_ms.max(from)))
            .sum()
    }

    fn scene_at(&self, ms: u64) -> &Scene {
        self.scenes.iter().rfind(|scene| scene.at_ms <= ms).unwrap_or(&self.scenes[0])
    }

    /// Someone held the highlight shortcut, and may have drawn around or under something.
    fn highlighted(&self, highlight: &Highlight) -> Candidate {
        let scene = self.scene_at(highlight.to_ms);
        let points = highlight.path.iter().map(|(x, y)| Rect::new(*x, *y, *x, *y));
        let drawn = points.reduce(|area, point| area.union(&point));
        let small = 24.0 * self.scale;
        let (texts, look) = match drawn {
            None => (Vec::new(), None),
            Some(area) if area.width().max(area.height()) < small => {
                let on = self.pointed_text(scene, area.center()).map(|(_, line)| line);
                (on.into_iter().collect(), Some(self.pointed_area(scene, area.center())))
            }
            Some(area) => {
                let near = area.grow(12.0 * self.scale);
                let inside = |line: &&TextLine| is_readable(line) && near.overlap(&line.rect) > 0.0;
                (scene.lines.iter().filter(inside).collect(), Some(near))
            }
        };
        let texts: Vec<&TextLine> =
            texts.into_iter().map(|line| self.uncovered(line, highlight.to_ms)).collect();
        let texts = blocks(&texts, self.scale);
        let what = if texts.is_empty() {
            String::new()
        } else {
            format!(" {}", list(&texts, MOST_QUOTES))
        };
        let last = (self.duration_ms as usize * SAMPLES_PER_SECOND / 1000).saturating_sub(1);
        Candidate {
            at_ms: highlight.from_ms,
            shot: (highlight.to_ms as usize * SAMPLES_PER_SECOND / 1000).min(last),
            line: clip(&format!("highlighted by the speaker:{what}"), LONGEST_LINE)
                .trim_end_matches(':')
                .into(),
            score: HIGHLIGHTED,
            spoken_over: look.is_none().then_some(highlight.to_ms - highlight.from_ms),
            look,
            needs_screen: false,
            new_screen: false,
        }
    }

    /// The pointer hides letters of what it marks, so look for the same text before it got there.
    fn uncovered<'s>(&'s self, line: &'s TextLine, at_ms: u64) -> &'s TextLine {
        let part = letters(&line.text);
        let whole = |other: &&TextLine| {
            let text = letters(&other.text);
            other.rect.overlap(&line.rect) > 0.0
                && text.len() > part.len()
                && (text.starts_with(&part) || text.ends_with(&part))
        };
        let before = self.scenes.iter().rev().skip_while(|scene| scene.at_ms > at_ms);
        before.flat_map(|scene| &scene.lines).find(whole).unwrap_or(line)
    }

    /// The pointer rested on something while someone talked. Dropped if something stronger happened
    /// meanwhile, as Clipy does.
    fn pointing(&self, others: &[Candidate]) -> Vec<Candidate> {
        let mut found: Vec<Candidate> = Vec::new();
        let mut used: Vec<u64> = Vec::new();
        for said in self.narration {
            let shared = |pause: &Pause| {
                said.to_ms.min(pause.to_ms).saturating_sub(said.from_ms.max(pause.from_ms))
            };
            let Some(pause) = self
                .pauses
                .iter()
                .filter(|pause| shared(pause) >= 1000 && !used.contains(&pause.from_ms))
                .max_by_key(|pause| shared(pause))
            else {
                continue;
            };
            let talked_until = said.to_ms.min(pause.to_ms);
            let window = pause.from_ms.saturating_sub(NEARBY_MS)..talked_until;
            if others.iter().any(|other| other.score >= 2.0 && window.contains(&other.at_ms)) {
                continue;
            }
            used.push(pause.from_ms);
            let scene = self.scene_at(pause.from_ms + 1);
            let still_until = self
                .scenes
                .iter()
                .map(|scene| scene.at_ms)
                .find(|at| *at > pause.from_ms)
                .unwrap_or(self.duration_ms);
            let on = self
                .pointed_text(scene, pause.at)
                .map(|(how, line)| format!(" {how} {}", quote(&line.text)));
            let on = on.unwrap_or_default();
            let still = still_until.saturating_sub(pause.from_ms);
            let still = if still >= BRIEF_MS {
                format!("; nothing on screen changed for {}", span(still))
            } else {
                String::new()
            };
            found.push(Candidate {
                at_ms: pause.from_ms,
                shot: pause.shot,
                line: clip(&format!("pointer rested{on}{still}"), LONGEST_LINE),
                score: 3.0 + (shared(pause) as f32 / 10_000.0).min(1.0),
                look: Some(self.pointed_area(scene, pause.at)),
                spoken_over: None,
                needs_screen: false,
                new_screen: false,
            });
        }
        found
    }

    fn pointed_text<'s>(
        &self,
        scene: &'s Scene,
        at: (f32, f32),
    ) -> Option<(&'static str, &'s TextLine)> {
        if let Some(line) = self.text_near(scene, at, 60.0) {
            let touching = line.rect.distance(at) <= 16.0 * self.scale;
            return Some((if touching { "on" } else { "near" }, line));
        }
        let level = scene.lines.iter().filter(|line| {
            is_readable(line)
                && line.rect.grow(12.0 * self.scale).same_row(&Rect::new(
                    at.0,
                    at.1,
                    at.0,
                    at.1 + 1.0,
                ))
        });
        level
            .min_by(|a, b| a.rect.distance(at).total_cmp(&b.rect.distance(at)))
            .map(|line| ("level with", line))
    }

    /// The pointer's surroundings, stretched along its row so a table cell keeps its label.
    fn pointed_area(&self, scene: &Scene, (x, y): (f32, f32)) -> Rect {
        let unit = self.scale;
        let around =
            Rect::new(x - 140.0 * unit, y - 70.0 * unit, x + 140.0 * unit, y + 70.0 * unit);
        let Some((_, on)) = self.pointed_text(scene, (x, y)) else { return around };
        let row = scene.lines.iter().filter(|line| {
            line.rect.same_row(&on.rect)
                && line.rect.left > x - 580.0 * unit
                && line.rect.right < x + 580.0 * unit
        });
        row.map(|line| Rect { top: around.top, bottom: around.bottom, ..line.rect }).fold(
            around,
            |area, line| {
                let wider = area.union(&line);
                if wider.width() <= WIDEST_LOOK * unit { wider } else { area }
            },
        )
    }

    /// Someone kept talking about a screen that did nothing. Show what they were looking at.
    fn spoken_without_change(&self, others: &[Candidate]) -> Vec<Candidate> {
        let mut found: Vec<Candidate> = Vec::new();
        for said in self.narration {
            let window = said.from_ms.saturating_sub(NEARBY_MS)..said.to_ms + NEARBY_MS;
            let scene = self.scene_at(said.from_ms);
            let busy = others
                .iter()
                .any(|other| other.score >= WORTH_A_LINE && window.contains(&other.at_ms));
            let pointed = self.pauses.iter().any(|pause| {
                others.iter().any(|other| other.at_ms == pause.from_ms && other.shot == pause.shot)
                    && pause.from_ms <= said.from_ms
                    && said.from_ms < pause.to_ms
            });
            let shown = found.last().is_some_and(|last| last.shot == scene.shot);
            if busy || pointed || shown || self.scenes[0].shot == scene.shot {
                continue;
            }
            found.push(Candidate {
                at_ms: said.from_ms,
                shot: scene.shot,
                line: "nothing on screen changed while this was said".into(),
                score: 1.5,
                look: None,
                spoken_over: Some(self.spoken(said.from_ms, said.to_ms)),
                needs_screen: true,
                new_screen: false,
            });
        }
        found
    }
}

pub const WIDEST_LOOK: f32 = 784.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str, left: f32, top: f32) -> TextLine {
        let width = text.chars().count() as f32 * 8.0;
        TextLine {
            text: text.into(),
            rect: Rect::new(left, top, left + width, top + 24.0),
            letters: vec![left, left + width],
        }
    }

    fn scene(at_ms: u64, lines: Vec<TextLine>, regions: Vec<Rect>) -> Scene {
        let share = union_all(&regions).map_or(0.0, |all| all.area() / (1000.0 * 800.0));
        Scene { at_ms, shot: at_ms as usize / 200, lines, regions, share, same_as: None }
    }

    fn said(from_ms: u64, to_ms: u64) -> Said {
        Said { from_ms, to_ms, text: "words".into() }
    }

    fn page() -> Vec<TextLine> {
        vec![
            text("Address", 100.0, 100.0),
            text("Postcode", 100.0, 200.0),
            text("Save", 100.0, 300.0),
            text("Notes", 100.0, 400.0),
            text("Total", 100.0, 500.0),
            text("Contact", 100.0, 600.0),
        ]
    }

    fn with(mut lines: Vec<TextLine>, more: TextLine) -> Vec<TextLine> {
        lines.push(more);
        lines
    }

    const WHOLE: Rect = Rect { left: 0.0, top: 0.0, right: 1000.0, bottom: 800.0 };

    fn find(scenes: &[Scene], pauses: &[Pause], narration: &[Said]) -> Vec<Candidate> {
        Recording {
            scenes,
            pauses,
            highlights: &[],
            narration,
            duration_ms: 60_000,
            width: 1000.0,
            height: 800.0,
            scale: 1.0,
        }
        .candidates()
    }

    fn pause(from_ms: u64, to_ms: u64, at: (f32, f32)) -> Pause {
        Pause { from_ms, to_ms, shot: from_ms as usize / 200 + 5, at }
    }

    #[test]
    fn a_highlight_outranks_everything_and_quotes_what_was_marked() {
        let scenes = [scene(0, page(), vec![WHOLE])];
        let narration = [said(5000, 9000)];
        let highlight = |path: &[(f32, f32)]| {
            let highlights = [Highlight { from_ms: 5000, to_ms: 7000, path: path.to_vec() }];
            let found = Recording {
                scenes: &scenes,
                pauses: &[pause(5200, 6800, (110.0, 210.0))],
                highlights: &highlights,
                narration: &narration,
                duration_ms: 60_000,
                width: 1000.0,
                height: 800.0,
                scale: 1.0,
            }
            .candidates();
            assert_eq!(found.len(), 2, "the pause is the same event: {found:?}");
            found[1].clone()
        };
        let resting = highlight(&[(110.0, 210.0)]);
        assert_eq!(resting.line, "highlighted by the speaker: \"Postcode\"");
        assert_eq!((resting.at_ms, resting.shot), (5000, 35));
        assert!(resting.score > 5.0 && resting.look.is_some());
        let drawn = highlight(&[(90.0, 190.0), (300.0, 190.0), (300.0, 320.0), (90.0, 320.0)]);
        assert_eq!(drawn.line, "highlighted by the speaker: \"Postcode\", \"Save\"");
        let unknown = highlight(&[]);
        let mut covered = page();
        covered[1] = text("ostcode", 108.0, 200.0);
        let scenes = [scene(0, page(), vec![WHOLE]), scene(4000, covered, vec![])];
        let marked = Recording {
            scenes: &scenes,
            pauses: &[],
            highlights: &[],
            narration: &[],
            duration_ms: 60_000,
            width: 1000.0,
            height: 800.0,
            scale: 1.0,
        };
        assert_eq!(marked.uncovered(&scenes[1].lines[1], 5000).text, "Postcode");
        assert_eq!(unknown.line, "highlighted by the speaker");
        assert_eq!((unknown.look, unknown.spoken_over), (None, Some(2000)));
    }

    #[test]
    fn a_message_is_quoted_with_what_the_pointer_was_on() {
        let message = text("Postcode is required", 100.0, 240.0);
        let scenes = [
            scene(0, page(), vec![WHOLE]),
            scene(9000, with(page(), message.clone()), vec![message.rect]),
        ];
        let found = find(&scenes, &[pause(5000, 9500, (110.0, 310.0))], &[]);
        assert_eq!(found[1].line, "pointer on \"Save\"; \"Postcode is required\" appeared");
        assert_eq!(found[1].look, Some(message.rect));
    }

    #[test]
    fn a_brief_message_says_how_long_it_stayed_and_its_leaving_is_minor() {
        let message = text("Saved", 700.0, 700.0);
        let scenes = [
            scene(0, page(), vec![WHOLE]),
            scene(9000, with(page(), message.clone()), vec![message.rect]),
            Scene { same_as: Some(0), ..scene(12_500, page(), vec![message.rect]) },
        ];
        let found = find(&scenes, &[], &[]);
        assert_eq!(found[1].line, "\"Saved\" appeared for 3.5 s");
        assert!(found[2].score < WORTH_A_LINE);
    }

    #[test]
    fn a_new_screen_is_named_by_its_largest_text_and_title() {
        let mut heading = text("Customers", 200.0, 100.0);
        heading.rect.right += 60.0;
        let lines =
            vec![text("shop.example/customers", 50.0, 5.0), text("Name", 200.0, 200.0), heading];
        let found =
            find(&[scene(0, page(), vec![WHOLE]), scene(9000, lines, vec![WHOLE])], &[], &[]);
        assert_eq!(found[0].line, "starts on \"Address\"");
        assert_eq!(found[1].line, "screen became \"Customers\" in \"shop.example/customers\"");
        assert!(found[1].new_screen);
    }

    #[test]
    fn a_clock_in_the_top_bar_is_not_news() {
        for clock in
            ["18:39", "9.05 am", "Dec 27 18:39", "Sun 27 Dec 18:39", "Sun, Dec 27, 9:41 PM"]
        {
            assert!(is_clock(clock), "{clock}");
        }
        for text in
            ["Total 18.50", "Starts 18:39", "Meeting with the whole team 18:39", "18:39 Lunch"]
        {
            assert!(!is_clock(text), "{text}");
        }
    }

    #[test]
    fn scrolling_is_minor() {
        let rows = |shift: f32| -> Vec<TextLine> {
            (0..8)
                .map(|i| text(&format!("Row number {i}"), 100.0, i as f32 * 60.0 + shift))
                .collect()
        };
        let found = find(
            &[scene(0, rows(200.0), vec![WHOLE]), scene(9000, rows(80.0), vec![WHOLE])],
            &[],
            &[],
        );
        assert_eq!(found[1].line, "scrolled");
        assert!(found[1].score < WORTH_A_LINE);
    }

    #[test]
    fn typing_becomes_one_line_from_start_to_end() {
        let field = Rect::new(100.0, 100.0, 300.0, 124.0);
        let scenes: Vec<Scene> = ["12 Tan", "12 Tanner", "14 Tanner Row"]
            .iter()
            .enumerate()
            .map(|(i, words)| scene(i as u64 * 2000, vec![text(words, 100.0, 100.0)], vec![field]))
            .collect();
        let found = find(&scenes, &[], &[]);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].line, "\"12 Tan\" became \"14 Tanner Row\"");
    }

    #[test]
    fn a_message_is_told_apart_from_what_a_closing_dialog_uncovers() {
        let dialog = Rect::new(80.0, 180.0, 400.0, 340.0);
        let open = vec![text("Address", 100.0, 100.0), text("Edit", 150.0, 250.0)];
        let saved = text("Address saved", 700.0, 700.0);
        let scenes = [
            scene(0, with(page(), text("Order", 100.0, 20.0)), vec![WHOLE]),
            scene(5000, open, vec![dialog]),
            scene(9000, with(page(), saved.clone()), vec![dialog, saved.rect]),
        ];
        assert_eq!(find(&scenes, &[], &[])[2].line, "\"Address saved\" appeared");
    }

    #[test]
    fn a_message_that_comes_back_is_still_news() {
        let error = text("Postcode is required", 100.0, 240.0);
        let scenes = [
            scene(0, page(), vec![WHOLE]),
            scene(3000, with(page(), error.clone()), vec![error.rect]),
            scene(6000, page(), vec![error.rect]),
            scene(9000, with(page(), error.clone()), vec![error.rect]),
        ];
        let found = find(&scenes, &[], &[]);
        assert_eq!(found[3].line, "\"Postcode is required\" appeared again");
        assert!(found[3].score >= 3.0);
    }

    #[test]
    fn text_partly_hidden_by_a_menu_did_not_change() {
        let menu = Rect::new(80.0, 180.0, 140.0, 260.0);
        let mut lines = page();
        lines[1] = text("code", 132.0, 200.0);
        lines.push(text("Unpaid", 84.0, 230.0));
        let scenes = [scene(0, page(), vec![WHOLE]), scene(5000, lines, vec![menu])];
        assert_eq!(find(&scenes, &[], &[])[1].line, "\"Unpaid\" appeared");
    }

    #[test]
    fn the_same_words_elsewhere_are_another_screen_not_a_scroll() {
        let words = ["Item", "Quantity", "Price", "Hinge", "Panel"];
        let lines = |left: f32, top: f32| -> Vec<TextLine> {
            words.iter().enumerate().map(|(i, w)| text(w, left, top + i as f32 * 50.0)).collect()
        };
        let mut other = lines(400.0, 300.0);
        other[4].rect.right += 90.0;
        other.extend(
            ["Invoice", "Designer", "Blocks", "Footer", "Totals", "Export"]
                .iter()
                .enumerate()
                .map(|(i, w)| text(w, 20.0, 100.0 + i as f32 * 50.0)),
        );
        let found = find(
            &[scene(0, lines(100.0, 100.0), vec![WHOLE]), scene(5000, other, vec![WHOLE])],
            &[],
            &[],
        );
        assert!(found[1].new_screen, "{}", found[1].line);
    }

    #[test]
    fn dragging_becomes_one_line_that_says_what_it_covered() {
        let total = text("Total due", 500.0, 500.0);
        let logo = |left, top| text("LOGO", left, top);
        let scenes = [
            scene(0, vec![logo(100.0, 100.0), total.clone()], vec![WHOLE]),
            scene(5000, vec![logo(200.0, 200.0), total], vec![Rect::new(80.0, 80.0, 260.0, 260.0)]),
            scene(5600, vec![logo(500.0, 510.0)], vec![Rect::new(180.0, 180.0, 600.0, 560.0)]),
        ];
        let found = find(&scenes, &[], &[]);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].line, "\"LOGO\" moved; \"Total due\" disappeared");
    }

    #[test]
    fn resting_on_something_while_talking_is_kept_and_says_nothing_happened() {
        let found = find(
            &[scene(0, page(), vec![WHOLE])],
            &[pause(5000, 30_000, (110.0, 310.0)), pause(40_000, 50_000, (110.0, 110.0))],
            &[said(6000, 12_000)],
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].line, "pointer rested on \"Save\"; nothing on screen changed for 55 s");
    }

    #[test]
    fn a_rest_beside_a_row_names_the_row() {
        let found = find(
            &[scene(0, page(), vec![WHOLE])],
            &[pause(5000, 9000, (500.0, 210.0))],
            &[said(5000, 9000)],
        );
        assert!(found[1].line.starts_with("pointer rested level with \"Postcode\""));
        assert!(found[1].look.unwrap().left <= 100.0);
    }

    #[test]
    fn a_menu_opening_and_closing_does_not_hide_the_menu() {
        let covered = |mut lines: Vec<TextLine>| {
            lines[1] = text("Post", 100.0, 200.0);
            lines
        };
        let menu = text("Find payment", 140.0, 220.0);
        let area = vec![Rect::new(130.0, 190.0, 300.0, 260.0)];
        let scenes = [
            scene(0, page(), vec![WHOLE]),
            scene(5000, with(covered(page()), menu), area.clone()),
            scene(20_000, page(), area),
        ];
        let found = find(&scenes, &[], &[]);
        assert_eq!(found[1].line, "\"Find payment\" appeared");
        assert_eq!(found[2].line, "\"Find payment\" disappeared");
    }

    #[test]
    fn a_video_sharpening_as_it_starts_is_not_a_moment() {
        let area = Rect::new(500.0, 500.0, 560.0, 540.0);
        let at =
            |ms| find(&[scene(0, page(), vec![WHOLE]), scene(ms, page(), vec![area])], &[], &[]);
        assert!(at(1000)[1].score < WORTH_A_LINE);
        assert!(at(20_000)[1].score >= WORTH_A_LINE);
    }

    #[test]
    fn misread_letters_are_not_changes_but_digits_are() {
        let read = |a: &str, b: &str| is_misread(&text(a, 0.0, 0.0), &text(b, 0.0, 0.0));
        assert!(read("Squash and kale", "Sauash and kale"));
        assert!(!read("12 Tanner Row", "14 Tanner Row"));
        assert!(!read("Save", "Saved"));
    }

    #[test]
    fn a_rest_is_dropped_when_something_appears_meanwhile() {
        let message = text("Failed", 100.0, 240.0);
        let scenes = [
            scene(0, page(), vec![WHOLE]),
            scene(9000, with(page(), message.clone()), vec![message.rect]),
        ];
        let found = find(&scenes, &[pause(8000, 20_000, (110.0, 310.0))], &[said(8000, 14_000)]);
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn talking_over_a_still_screen_without_a_pointer_is_kept_once() {
        let other = vec![text("Settings page", 50.0, 400.0)];
        let scenes = [scene(0, page(), vec![WHOLE]), scene(5000, other, vec![WHOLE])];
        let found = find(&scenes, &[], &[said(20_000, 24_000), said(26_000, 30_000)]);
        assert_eq!(found.len(), 3);
        assert_eq!(found[2].line, "nothing on screen changed while this was said");
        assert_eq!(found[2].spoken_over, Some(4000));
    }

    #[test]
    fn a_table_cell_keeps_its_row_label_in_the_picture() {
        let lines = vec![text("Kestrel Joinery", 210.0, 240.0), text("€411.75", 700.0, 240.0)];
        let found = find(
            &[scene(0, lines, vec![WHOLE])],
            &[pause(5000, 30_000, (740.0, 250.0))],
            &[said(6000, 12_000)],
        );
        let look = found[1].look.unwrap();
        assert!(look.left <= 210.0 && look.right >= 756.0, "{look:?}");
    }

    #[test]
    fn links_in_screen_text_are_defused_and_long_text_is_cut() {
        assert_eq!(quote("[look](http://x.test)"), "\"[look] (http://x.test)\"");
        assert_eq!(quote(&"a".repeat(300)).chars().count(), LONGEST_QUOTE + 2);
    }

    #[test]
    fn scale_follows_text_height() {
        let mut tall = text("a", 0.0, 0.0);
        tall.rect.bottom = 48.0;
        assert_eq!(guess_scale([&tall]), 2.0);
        assert_eq!(guess_scale([]), 1.0);
    }
}
