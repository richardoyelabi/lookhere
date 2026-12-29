//! Spend a token budget on the moments that matter most.

use crate::geometry::Rect;
use crate::moments::{Candidate, WIDEST_LOOK, WORTH_A_LINE};
use crate::speech::Said;
use crate::tokens;

const BUDGET_MS: u64 = 5 * 60_000;
/// Agreed with Richard: everything in a bundle, opened, for five minutes.
const EVERYTHING: u64 = 6_400;
const INDEX: u64 = 2_000;
/// The title and reading notes.
const HEADER: u64 = 400;
/// An ID, a time and links on each line.
const LINE_EXTRAS: u64 = 16;
/// Moments get at least this share of the text, however much was said.
const LINES_SHARE: f64 = 0.35;
const LOOK_SHARE: f64 = 0.45;
const SCREENS: u64 = 3;
/// Very short recordings get what a minute would, or they could hold nothing.
const SHORTEST_MS: u64 = 60_000;
/// Image costs step up every 28 pixels, so sizes end on a step.
const STEP: f32 = 28.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Crop {
    /// In video pixels.
    pub area: Rect,
    pub width: u32,
    pub height: u32,
}

impl Crop {
    fn cost(&self) -> u64 {
        u64::from(tokens::image(self.width, self.height))
    }

    /// Room around `area`, at one image pixel per interface pixel, kept on the screen.
    pub fn look(area: &Rect, scale: f32, screen: (f32, f32)) -> Crop {
        let side = |from: f32, to: f32, least: f32, most: f32, limit: f32| {
            let padded = ((to - from) / scale + 32.0).clamp(least, most);
            let size = ((padded / STEP).ceil() * STEP).min((limit / scale / STEP).ceil() * STEP);
            let length = (size * scale).min(limit);
            let start = ((from + to - length) / 2.0).clamp(0.0, limit - length);
            (start, start + length, size as u32)
        };
        let (left, right, width) = side(area.left, area.right, 280.0, WIDEST_LOOK, screen.0);
        let (top, bottom, height) = side(area.top, area.bottom, 112.0, 420.0, screen.1);
        Crop { area: Rect::new(left, top, right, bottom), width, height }
    }

    pub fn whole(scale: f32, screen: (f32, f32)) -> Crop {
        let shrink = (1.0 / scale).min(1280.0 / screen.0.max(screen.1));
        Crop {
            area: Rect::new(0.0, 0.0, screen.0, screen.1),
            width: (screen.0 * shrink).round() as u32,
            height: (screen.1 * shrink).round() as u32,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Chosen {
    pub candidate: Candidate,
    pub look: Option<Crop>,
    pub screen: Option<Crop>,
}

pub struct Choice {
    pub moments: Vec<Chosen>,
    pub left_out: usize,
}

fn by_score(candidates: &[Candidate]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by(|a, b| candidates[*b].score.total_cmp(&candidates[*a].score));
    order
}

pub fn choose(
    candidates: Vec<Candidate>,
    narration: &[Said],
    duration_ms: u64,
    scale: f32,
    screen: (f32, f32),
) -> Choice {
    let length = duration_ms.max(SHORTEST_MS);
    let share = |budget: u64| budget * length / BUDGET_MS;
    let speech: u64 = narration.iter().map(|said| u64::from(tokens::text(&said.text)) + 1).sum();
    // The header costs the same however short the recording is.
    let text = share(INDEX - HEADER);
    let mut for_lines = text.saturating_sub(speech).max((share(INDEX) as f64 * LINES_SHARE) as u64);
    let mut for_images = share(EVERYTHING - HEADER).saturating_sub(speech);

    let order = by_score(&candidates);
    let mut listed = vec![false; candidates.len()];
    for index in &order {
        let cost = u64::from(tokens::text(&candidates[*index].line)) + LINE_EXTRAS;
        if candidates[*index].score >= WORTH_A_LINE && cost <= for_lines {
            listed[*index] = true;
            for_lines -= cost;
            for_images = for_images.saturating_sub(cost);
        }
    }

    let mut looks: Vec<Option<Crop>> = vec![None; candidates.len()];
    let mut for_looks = (for_images as f64 * LOOK_SHARE) as u64;
    for index in order.iter().filter(|index| listed[**index]) {
        let Some(area) = candidates[*index].look else { continue };
        let crop = Crop::look(&area, scale, screen);
        if crop.cost() <= for_looks {
            for_looks -= crop.cost();
            for_images -= crop.cost();
            looks[*index] = Some(crop);
        }
    }

    let whole = Crop::whole(scale, screen);
    let affordable = (for_images / whole.cost()).min(share(SCREENS).max(1));
    let mut talked_over: Vec<(u64, usize)> = candidates
        .iter()
        .enumerate()
        .filter(|(index, _)| listed[*index])
        .filter_map(|(index, candidate)| Some((candidate.spoken_over?, index)))
        .collect();
    talked_over.sort_by_key(|(spoken, index)| (std::cmp::Reverse(*spoken), *index));
    let screens: Vec<usize> =
        talked_over.iter().take(affordable as usize).map(|(_, index)| *index).collect();

    for (index, candidate) in candidates.iter().enumerate() {
        listed[index] &= !candidate.needs_screen || screens.contains(&index);
    }
    let changes = candidates.iter().filter(|candidate| !candidate.needs_screen).count();
    let moments: Vec<Chosen> = candidates
        .into_iter()
        .zip(looks)
        .enumerate()
        .filter(|(index, _)| listed[*index])
        .map(|(index, (candidate, look))| Chosen {
            candidate,
            look,
            screen: screens.contains(&index).then(|| whole.clone()),
        })
        .collect();
    let kept = moments.iter().filter(|moment| !moment.candidate.needs_screen).count();
    Choice { left_out: changes - kept, moments }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (f32, f32) = (2560.0, 1600.0);

    fn candidate(at_ms: u64, score: f32) -> Candidate {
        Candidate {
            at_ms,
            shot: 0,
            line: "\"Postcode is required\" appeared".into(),
            score,
            look: Some(Rect::new(1000.0, 500.0, 1300.0, 560.0)),
            spoken_over: Some(at_ms),
            needs_screen: false,
            new_screen: false,
        }
    }

    fn cost(choice: &Choice) -> u64 {
        let images = choice.moments.iter().flat_map(|m| [&m.look, &m.screen]).flatten();
        let lines: u64 = choice
            .moments
            .iter()
            .map(|m| u64::from(tokens::text(&m.candidate.line)) + LINE_EXTRAS)
            .sum();
        images.map(Crop::cost).sum::<u64>() + lines
    }

    #[test]
    fn a_busy_recording_stays_in_budget_and_keeps_the_best() {
        let mut candidates: Vec<_> = (0..500).map(|i| candidate(i * 600, 2.0)).collect();
        candidates[250].score = 5.0;
        let said = Said { from_ms: 0, to_ms: 300_000, text: "word ".repeat(750) };
        let choice = choose(candidates, std::slice::from_ref(&said), 300_000, 2.0, SCREEN);
        let total = cost(&choice) + HEADER + u64::from(tokens::text(&said.text));
        assert!(total <= EVERYTHING, "{total}");
        assert!(choice.moments.iter().any(|m| m.candidate.at_ms == 150_000 && m.look.is_some()));
        assert_eq!(choice.moments.len() + choice.left_out, 500);
        assert!(choice.moments.is_sorted_by_key(|m| m.candidate.at_ms));
    }

    #[test]
    fn a_short_recording_has_room_for_several_moments() {
        let line = "\"Orders\" became \"Checkout\"; \"Order 4471 is waiting for payment\" became \"Postcode is not valid\"";
        let candidates =
            (0..5).map(|i| Candidate { line: line.into(), ..candidate(i * 3000, 2.0) });
        let said = Said { from_ms: 0, to_ms: 15_000, text: "word ".repeat(30) };
        let choice = choose(candidates.collect(), &[said], 20_000, 2.0, SCREEN);
        assert_eq!((choice.moments.len(), choice.left_out), (5, 0));
    }

    #[test]
    fn whole_screens_go_to_what_was_talked_over_most() {
        let choice =
            choose((1..6).map(|i| candidate(i * 1000, 2.0)).collect(), &[], 300_000, 2.0, SCREEN);
        let screens: Vec<_> = choice
            .moments
            .iter()
            .filter(|m| m.screen.is_some())
            .map(|m| m.candidate.at_ms)
            .collect();
        assert_eq!(screens, [3000, 4000, 5000]);
    }

    #[test]
    fn minor_changes_are_only_counted() {
        let choice = choose(vec![candidate(0, 0.5)], &[], 300_000, 2.0, SCREEN);
        assert_eq!((choice.moments.len(), choice.left_out), (0, 1));
    }

    #[test]
    fn a_line_that_only_introduces_a_picture_goes_when_the_picture_does() {
        let mut candidates: Vec<_> = (2..8).map(|i| candidate(i * 1000, 2.0)).collect();
        candidates.insert(0, Candidate { needs_screen: true, ..candidate(1000, 2.0) });
        let choice = choose(candidates, &[], 300_000, 2.0, SCREEN);
        assert_eq!((choice.moments.len(), choice.left_out), (6, 0));
    }

    #[test]
    fn crops_are_halved_on_a_dense_screen_and_stay_on_it() {
        let crop = Crop::look(&Rect::new(2500.0, 0.0, 2560.0, 40.0), 2.0, SCREEN);
        assert_eq!((crop.width, crop.height), (280, 112));
        assert_eq!(crop.area, Rect::new(2000.0, 0.0, 2560.0, 224.0));
        let whole = Crop::whole(2.0, SCREEN);
        assert_eq!((whole.width, whole.height), (1280, 800));
    }

    #[test]
    fn a_narrow_phone_screen_limits_crops() {
        let crop = Crop::look(&Rect::new(0.0, 0.0, 1080.0, 300.0), 3.0, (1080.0, 2400.0));
        assert_eq!((crop.area.left, crop.area.right), (0.0, 1080.0));
        assert_eq!(crop.width, 364);
    }
}
